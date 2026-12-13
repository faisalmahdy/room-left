//! Opt-in, read-only Windows UI Automation. Only inspect visible labels after
//! verifying the selected browser document's URL. No browser profile access.
use std::{mem::size_of, thread, time::Duration};

use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
};

use super::{amounts, resets, Balance};

const MULTIPLE: &str =
    "More than one matching window is open. Leave just one visible and sync again.";
const MIXED: &str =
    "Open the page in a tab by itself. Close split views or embedded dialogs and retry.";

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Billing,
    Usage,
}

impl Page {
    /// Match the HTTPS document URL, never an editable address bar or tab title.
    fn matches(self, value: &str) -> bool {
        let path = value.split(['?', '#']).next().unwrap_or_default();
        let path = path.strip_suffix('/').unwrap_or(path);
        match self {
            Self::Billing => matches!(
                path,
                "https://platform.claude.com/spending/billing"
                    | "https://platform.claude.com/settings/billing"
            ),
            Self::Usage => path == "https://claude.ai/settings/usage" || Self::usage_dialog(value),
        }
    }

    // Signed-in Claude currently redirects Settings → Usage into a dialog.
    // Require the exact panel fragment as well as the HTTPS home document.
    fn usage_dialog(url: &str) -> bool {
        matches!(url, "https://claude.ai/new#settings/usage" | "https://claude.ai/#settings/usage")
    }

    fn need_tab(self) -> &'static str {
        match self {
            Self::Billing => "Open Billing in Comet or another supported browser. Keep the balance visible and sync again.",
            Self::Usage => "Check that you’re signed in to Claude. Open Settings → Usage and keep Limit resets visible.",
        }
    }

    fn unavailable(self) -> &'static str {
        match self {
            Self::Billing => {
                "Couldn’t read Billing. Keep the credit amounts in view and try again."
            }
            Self::Usage => "Couldn’t read Usage. Keep Limit resets in view and try again.",
        }
    }
}

fn browser(hwnd: HWND, comet_pid: Option<u32>) -> bool {
    // SAFETY: handles come from EnumWindows, output buffers are stack-owned
    // and their capacities are passed to the OS. No process memory is read.
    unsafe {
        // In dedicated mode reject other windows before even reading their
        // titles. A closed Comet session must never select a personal tab.
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, Some(&mut pid)) == 0
            || comet_pid.is_some_and(|expected| pid != expected)
        {
            return false;
        }
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return false;
        }
        let mut class = [0; 64];
        let n = GetClassNameW(hwnd, &mut class) as usize;
        if !matches!(
            String::from_utf16_lossy(&class[..n]).as_str(),
            "Chrome_WidgetWin_1" | "MozillaWindowClass"
        ) {
            return false;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
        .is_err()
            || cloaked != 0
        {
            return false;
        }
        let mut title = [0; 512];
        let n = GetWindowTextW(hwnd, &mut title) as usize;
        let title = String::from_utf16_lossy(&title[..n]).to_ascii_lowercase();
        #[cfg(test)]
        if !title.starts_with("room left billing fixture ") {
            return false;
        }
        if !title.contains("billing") && !title.contains("claude") && !title.contains("usage") {
            return false;
        }
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut path = [0; 1024];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        if ok.is_err() {
            return false;
        }
        let path = String::from_utf16_lossy(&path[..len as usize]).to_ascii_lowercase();
        match path.rsplit('\\').next() {
            Some("comet.exe") => true,
            Some(
                "msedge.exe" | "chrome.exe" | "brave.exe" | "firefox.exe" | "vivaldi.exe"
                | "opera.exe",
            ) => comet_pid.is_none(),
            _ => false,
        }
    }
}

struct Candidates {
    comet_pid: Option<u32>,
    handles: Vec<HWND>,
}

unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
    // SAFETY: EnumWindows invokes this synchronously with the caller's collection.
    let candidates = unsafe { &mut *(param.0 as *mut Candidates) };
    if browser(hwnd, candidates.comet_pid) {
        candidates.handles.push(hwnd);
    }
    BOOL(1)
}

fn document_url(doc: &IUIAutomationElement) -> Option<String> {
    // SAFETY: these COM objects are used only on the creating MTA thread.
    unsafe {
        if doc.CurrentIsOffscreen().map_or(true, |v| v.as_bool()) {
            return None;
        }
        let value = doc
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .and_then(|pattern| pattern.CurrentValue())
            .or_else(|_| {
                doc.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                    UIA_LegacyIAccessiblePatternId,
                )?
                .CurrentValue()
            });
        value.ok().map(|url| url.to_string())
    }
}

fn visible_text(
    ui: &IUIAutomation2,
    doc: &IUIAutomationElement,
    page: Page,
) -> windows::core::Result<Vec<String>> {
    // SAFETY: the Document was just checked. Batch the text and visibility
    // properties in one UIA request, without reading form control values.
    unsafe {
        let mut labels =
            ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_TextControlTypeId.0.into())?;
        let cache = ui.CreateCacheRequest()?;
        cache.AddProperty(UIA_NamePropertyId)?;
        cache.AddProperty(UIA_IsOffscreenPropertyId)?;
        if page == Page::Usage {
            // Some browsers expose a reset's label only on the button itself.
            // Its accessible name is sufficient. Never request an action pattern.
            let buttons = ui.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &UIA_ButtonControlTypeId.0.into(),
            )?;
            labels = ui.CreateOrCondition(&labels, &buttons)?;
            cache.AddProperty(UIA_ControlTypePropertyId)?;
        }
        let items = doc.FindAllBuildCache(TreeScope_Descendants, &labels, &cache)?;
        let n = items.Length()?;
        if n > 4096 {
            return Ok(vec![]);
        }
        let mut lines = Vec::new();
        for i in 0..n {
            let item = items.GetElement(i)?;
            // An invisible item breaks adjacency between a label and amount.
            if item.CachedIsOffscreen()?.as_bool() {
                lines.push(String::new());
                continue;
            }
            let name = item.CachedName()?.to_string();
            let normalized =
                name.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase();
            if page == Page::Usage {
                if normalized == "reset for free" || normalized.starts_with("reset for free ") {
                    // Chromium may also expose the button's nested text.
                    if lines.last().is_none_or(|s| s != "reset for free") {
                        lines.push("reset for free".into());
                    }
                    continue;
                } else if item.CachedControlType()? == UIA_ButtonControlTypeId {
                    continue;
                }
            }
            if !normalized.is_empty() {
                lines.push(normalized);
            }
        }
        Ok(lines)
    }
}

fn capture(candidates: &Candidates, page: Page) -> Result<Vec<String>, &'static str> {
    let unavailable = page.unavailable();
    // SAFETY: read_page() initializes COM before calling us. Every interface is
    // released here, on this thread, before the apartment is uninitialized.
    unsafe {
        let ui: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| unavailable)?;
        ui.SetConnectionTimeout(1200).map_err(|_| unavailable)?;
        ui.SetTransactionTimeout(1800).map_err(|_| unavailable)?;
        let document = ui
            .CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_DocumentControlTypeId.0.into())
            .map_err(|_| unavailable)?;
        let mut found = None;
        for &hwnd in &candidates.handles {
            if candidates.comet_pid.is_some() && !browser(hwnd, candidates.comet_pid) {
                continue;
            }
            let Ok(root) = ui.ElementFromHandle(hwnd) else { continue };
            // Chromium enables its accessibility tree lazily on first use.
            // Check the outer document, never a matching nested frame.
            let find = || root.FindAll(TreeScope_Descendants, &document);
            let Ok(mut docs) = find() else { continue };
            if docs.Length().unwrap_or(0) == 0 {
                thread::sleep(Duration::from_millis(350));
                docs = find().map_err(|_| unavailable)?;
            }
            let Ok(doc) = docs.GetElement(0) else { continue };
            if !document_url(&doc).is_some_and(|url| page.matches(&url)) {
                continue;
            }
            // A second document could be another split pane or an embedded
            // frame. Never treat its text as part of the selected page.
            for i in 1..docs.Length().map_err(|_| unavailable)? {
                if !docs
                    .GetElement(i)
                    .and_then(|e| e.CurrentIsOffscreen())
                    .map_err(|_| unavailable)?
                    .as_bool()
                {
                    return Err(MIXED);
                }
            }
            if found.replace((hwnd, doc)).is_some() {
                return Err(MULTIPLE);
            }
        }
        let (hwnd, doc) = found.ok_or(page.need_tab())?;
        let url = document_url(&doc).filter(|url| page.matches(url)).ok_or(page.need_tab())?;
        let panel = if Page::usage_dialog(&url) {
            // Do not collect chat or sidebar text behind the modal.
            let dialog = ui
                .CreatePropertyCondition(
                    UIA_ControlTypePropertyId,
                    &UIA_WindowControlTypeId.0.into(),
                )
                .map_err(|_| unavailable)?;
            let windows = doc.FindAll(TreeScope_Descendants, &dialog).map_err(|_| unavailable)?;
            if windows.Length().map_err(|_| unavailable)? != 1 {
                return Err(page.need_tab());
            }
            let settings = windows.GetElement(0).map_err(|_| unavailable)?;
            if settings.CurrentName().map_err(|_| unavailable)?.to_string() != "Settings"
                || settings.CurrentIsOffscreen().map_err(|_| unavailable)?.as_bool()
            {
                return Err(page.need_tab());
            }
            settings
        } else {
            doc.clone()
        };
        let lines = visible_text(&ui, &panel, page).map_err(|_| unavailable)?;
        if !browser(hwnd, candidates.comet_pid) || document_url(&doc).as_ref() != Some(&url) {
            return Err(page.need_tab());
        }
        Ok(lines)
    }
}

fn read_page(page: Page, comet_pid: Option<u32>) -> Result<Vec<String>, &'static str> {
    let mut candidates = Candidates { comet_pid, handles: Vec::new() };
    // SAFETY: candidates lives for the synchronous enumeration. Each successful
    // COM initialization is balanced by CoUninitialize on this worker.
    unsafe {
        EnumWindows(Some(collect), LPARAM((&mut candidates as *mut Candidates) as isize))
            .map_err(|_| page.unavailable())?;
        if candidates.handles.is_empty() {
            return Err(page.need_tab());
        }
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().map_err(|_| page.unavailable())?;
        let result = capture(&candidates, page);
        CoUninitialize();
        result
    }
}

pub(super) fn read() -> Result<Balance, &'static str> {
    amounts::parse(&read_page(Page::Billing, None)?)
}

pub(super) fn read_resets(comet_pid: Option<u32>) -> Result<resets::ResetSnapshot, &'static str> {
    resets::parse(&read_page(Page::Usage, comet_pid)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "run with scripts/test-console.cjs and an isolated Chromium window"]
    fn browser_fixture() {
        match std::env::var("ROOMLEFT_FIXTURE").as_deref() {
            Ok("visible") => {
                let balance = read().unwrap();
                assert_eq!(balance.credit_micros, Some(0));
                assert_eq!(balance.promotional_micros, Some(12_340_000));
            }
            Ok("unrelated") => assert_eq!(read(), Err(Page::Billing.need_tab())),
            Ok("offscreen") => assert!(read().is_err()),
            Ok("frame") => assert_eq!(read(), Err(MIXED)),
            Ok("multiple") => assert_eq!(read(), Err(MULTIPLE)),
            Ok("resets") => {
                let lines = read_page(Page::Usage, None).unwrap();
                assert_eq!(lines.iter().filter(|s| *s == "reset for free").count(), 1);
                assert_eq!(read_resets(None).unwrap().count, 1);
                assert_eq!(read(), Err(Page::Billing.need_tab()));
            }
            Ok("resets-unrelated") => {
                assert_eq!(read_resets(None).err(), Some(Page::Usage.need_tab()))
            }
            Ok("resets-dialog") => {
                assert_eq!(read_resets(None).unwrap().count, 2);
                // The valid dialog belongs to the browser, never this test binary.
                assert_eq!(
                    read_resets(Some(std::process::id())).err(),
                    Some(Page::Usage.need_tab())
                );
            }
            Ok("resets-offscreen") => assert!(read_resets(None).is_err()),
            Ok("resets-frame") => assert_eq!(read_resets(None).err(), Some(MIXED)),
            Ok("resets-multiple") => assert_eq!(read_resets(None).err(), Some(MULTIPLE)),
            _ => panic!("Use scripts/test-console.cjs"),
        }
    }

    #[test]
    fn only_the_official_https_billing_document_matches() {
        for url in [
            "https://platform.claude.com/spending/billing",
            "https://platform.claude.com/settings/billing/?tab=credits#section",
        ] {
            assert!(Page::Billing.matches(url));
            assert!(!Page::Usage.matches(url));
        }
        for url in [
            "https://platform.claude.com.example.org/spending/billing",
            "https://platform.claude.com@other.org/spending/billing",
            "https://platform.claude.com/spending/billing/other",
            "https://platform.claude.com/spending/api-usage",
            "https://example.org/?next=https://platform.claude.com/spending/billing",
            "http://platform.claude.com/spending/billing",
            "file:///billing",
            "",
        ] {
            assert!(!Page::Billing.matches(url));
        }
    }

    #[test]
    fn resets_require_the_official_subscription_usage_document() {
        for url in [
            "https://claude.ai/settings/usage",
            "https://claude.ai/settings/usage/?panel=limits#resets",
            "https://claude.ai/new#settings/usage",
        ] {
            assert!(Page::Usage.matches(url));
            assert!(!Page::Billing.matches(url));
        }
        for url in [
            "http://claude.ai/settings/usage",
            "https://claude.ai.example.org/settings/usage",
            "https://claude.ai@example.org/settings/usage",
            "https://example.org/?next=https://claude.ai/settings/usage",
            "https://claude.ai/settings/usage/child",
            "https://claude.ai/settings/billing",
            "https://claude.ai/new",
            "https://claude.ai/new#settings/billing",
            "https://claude.ai/chat/example#settings/usage",
            "https://example.org/new#settings/usage",
            "https://platform.claude.com/spending/api-usage",
            "",
        ] {
            assert!(!Page::Usage.matches(url));
        }
    }
}
