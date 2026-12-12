# <img src="app/src-tauri/icons/128x128.png" alt="" width="36" align="absmiddle"> Room Left for Windows

**[Download Room Left 0.4.2 for Windows x64](https://github.com/faisalmahdy/room-left/releases/download/v0.4.2/RoomLeft_0.4.2_x64-setup.exe)** · [SHA-256](https://github.com/faisalmahdy/room-left/releases/download/v0.4.2/SHA256SUMS.txt) · [All releases](https://github.com/faisalmahdy/room-left/releases)

**See which AI apps are ready and when blocked ones reset.** Room Left follows
Claude, Codex, Grok and Antigravity from the Windows tray or a
[floating desktop widget](#desktop-widget). Each meter shows how much you
have left before a limit and when that allowance resets.

<p align="center">
  <img src="docs/overview.png" width="375" alt="Room Left showing remaining quotas and reset times for four apps with sample readings">
  <img src="docs/detail.png" width="375" alt="Claude detail with three limits, daily budgets and quota history using sample readings">
</p>

## Get started

1. Use Windows 10 or 11 x64 with the WebView2 runtime. Install and sign in to
   the official command-line tool for each app you want to track.
2. Quit any portable copy from its tray menu, then run the installer from the
   [latest release](https://github.com/faisalmahdy/room-left/releases/latest)
   or [build locally](#build-locally). The installer is unsigned, so Windows
   may show an unknown publisher warning.
3. Look for the mint wave icon in Start. Click the tray icon to bring Room
   Left back. The tray still shows live availability or a pinned quota. Under
   **Settings**, choose your apps, theme, check interval and whether to start
   with Windows. Right-click the tray icon to quit.

### Upgrading from Sisa 0.3.0

Room Left is the new name for Sisa. Windows lists them separately, but they
share the same local settings and history.

1. In Sisa, turn off **Start with Windows** if enabled, then quit from the tray.
2. If you installed Sisa, uninstall it and **leave the option to delete app
   data unchecked**. Portable users can skip this step.
3. Install Room Left. Turn **Start with Windows** back on if desired.

The [original 0.3.0 release](https://github.com/faisalmahdy/room-left/releases/tag/v0.3.0)
is still available.

## Desktop widget

Click **−** on any page to minimize Room Left to a floating button.
It shows how many apps are ready. Pin a quota to see its remaining percentage
instead. A dash means the pinned reading is unavailable.

The widget shows the logos of the apps you track. The logos are bundled
with Room Left and work offline.

<p align="center">
  <img src="docs/widget.png" width="144" alt="Claude, Codex, Grok and Antigravity logos above a count of 3 of 4 apps ready">
  <img src="docs/widget-pin.png" width="144" alt="The same button showing 43% left for a pinned Claude quota">
</p>

- Click the reading to reopen the page you were using. Switch to another app
  to collapse it again. The regular tray flyout still closes when you click away.
- Drag the dotted handle to move the button or mini strip. Room Left remembers
  its position and keeps expanded pages inside the monitor's work area.
- Click **×** to hide the widget. To bring it back, right-click the Room Left
  tray icon and choose **Show desktop widget**.

## Pick a quota design

Click **Bars**, **Blocks**, **Rings** or **Compact** to change the overview
immediately. Each shows the same percentage **left** and time to reset. Bars
and Blocks also mark the amount you would have left at an even pace.

<p align="center">
  <img src="docs/blocks.png" width="30%" alt="Blocks divide each allowance into tenths">
  <img src="docs/rings.png" width="30%" alt="Rings show a gauge beside each quota">
  <img src="docs/compact.png" width="30%" alt="Compact fits the numbers into fewer lines">
</p>

- **[Customize](docs/customize.png)** lets you reorder apps, set a different
  style for any app and choose the quotas to show. A hidden limit still counts
  toward availability. New limits appear automatically. Reset layout restores
  the defaults without touching alerts, theme or tracking.
- **Pin** one limit in Customize or in the app's details to put its remaining
  percentage in the tray. Hover for the name and reset. Missing or stale pins
  show a warning. Unpin to return to the icon showing the share of apps ready.
- **Mini view** is a movable, always-on-top strip. Each app shows its visible
  pinned limit or the lowest remaining nonempty quota. A blocked app shows
  its reset countdown when known. Hover for details or click an app to open it.

<p align="center"><img src="docs/mini.png" width="416" alt="Mini view with a Codex reset countdown and three remaining percentages"></p>

- **Resets** groups resets that restore access first. If two account limits
  are empty, the later reset is the one that matters. Hitting a single
  model or pool limit can leave other models available.
- **App details** show all reported limits, plan extras such as Codex credits,
  spare resets and Claude activity when available. The chart covers the
  current window only. The dashed line is a steady pace, not a prediction.
- **Quota alerts** are opt-in for the installed app. Select 10%, 20% or 30%
  left for a low warning. Room Left also watches for critical levels at 5% and
  a confirmed refill after a limit was empty. The first reading is silent.
- **F5** or **Ctrl+R** refreshes the selected provider or the overview.
  **Esc** goes back or hides Room Left. A provider paused after token use needs
  an individual retry.

## Readings and privacy

| App | Source |
|---|---|
| Claude | Claude Code's `claude -p "/usage"` report |
| Codex / ChatGPT | `codex app-server` using `account/rateLimits/read` |
| Grok | `grok agent stdio` using `x.ai/billing`. If unavailable, Room Left reads the Grok CLI's saved sign-in to contact its billing endpoint directly with redirects disabled. |
| Antigravity | `agy -p "/usage" --output-format json`. This CLI may start configured MCP servers during a check. |

Room Left checks the accounts currently signed in through those tools. It has no
analytics service, cloud sync or browser cookie access. Provider status checks
are designed to avoid prompts. If Claude Code or Antigravity reports a model
turn or token use, Room Left rejects that result and pauses automatic checks for
that provider. Check your CLI version before retrying.

The readings, preferences and history are stored under
`%APPDATA%\io.github.faisalmahdy.sisa`. These files can include private usage
and local activity. Keep them out of public bug reports. Room Left loads recent
history once, rotates the log at 8 MiB with one previous segment, and sends
at most 1,024 points per chart to the interface.

Each provider checks independently, every five minutes by default and shortly
after a known reset. Failures or readings older than 15 minutes dim the old
figures. Passed resets hide the old percentage until there is a new reading.
Unavailable apps do not count as ready. Apps with no installed CLI and no
prior reading are listed separately.

## Build locally

Use a current stable Windows Rust toolchain and MSVC build tools with the
Windows SDK, or MinGW with the GNU Rust toolchain. The helper script detects
`C:\mingw64` and uses `C:\roomleft-target` for project paths containing spaces
unless you set `CARGO_TARGET_DIR`.

```powershell
.\scripts\build.ps1 test
.\scripts\build.ps1          # release executable
.\scripts\build.ps1 run      # keep the window open for development
.\scripts\build.ps1 bundle   # NSIS installer, requires Node.js and npm
```

The executable is under `release\` in the target directory. Keep
`WebView2Loader.dll` beside it if present. The installer is under
`release\bundle\nsis\`. Launch with `--quiet` for tray-only startup or
`--widget` for the floating button. Running `roomleft.exe --widget` also
opens the button if Room Left is already running.

The app uses plain HTML, CSS and JavaScript with no frontend build step.
To exercise the interface with synthetic readings and a local Chromium browser,
run the following from the repository root.

```powershell
npm install --no-save --no-package-lock --ignore-scripts playwright-core@1.66.0
$env:CHROME_PATH = "$env:ProgramFiles\Google\Chrome\Application\chrome.exe"
node scripts/test-ui.cjs
```

The Tide icon and installer graphics are checked in. To regenerate them after
editing [the SVG](app/ui/logos/tide.svg), use the same Chromium setup on
Windows and run `node scripts/make-icons.cjs`. It writes the PNGs, a ten-size
Windows icon and the two NSIS bitmaps to `app/src-tauri/icons`.

The Rust workspace contains the provider readers and display rules in
`crates/core` and the Windows host, scheduler, history and tray in
`app/src-tauri`. The interface is in `app/ui`. The tests do not poll providers.

## Credits and licence

Room Left is an independent Windows project inspired by
[Headroom](https://github.com/kylezantos/headroom) by Kyle Zantos and its
[interactive usage demo](https://headroom.day/). It has its own name and icon.
The screenshots here use synthetic data.

Licensed under the [GNU General Public License v3.0](LICENSE).
See [NOTICE.md](NOTICE.md) for attribution. Room Left is not affiliated with
Headroom or the AI providers. Product names are trademarks of their owners.
