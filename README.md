# Sisa

**Which of your AI apps can you use right now, and when are the rest back?** Sisa answers
that from the Windows system tray, for Claude, Codex, Grok and Antigravity side by side.

*Sisa* is Indonesian for "what's left", as in *sisa kuota*.

<p align="center">
  <img src="docs/overview.png" width="384" alt="The Sisa flyout with sample data. Headline: Claude and Antigravity ready. Next reset: Codex in 58 minutes. Claude shows two weekly meters at 36% and 21% left. Codex and Grok show Limit reached with their reset times. Antigravity shows its Gemini weekly meter at 77% left.">
  <img src="docs/detail.png" width="384" alt="Claude in detail, with sample data: each weekly limit with its reset time, how it stands against an even pace and a daily budget, above a chart of what was left over the week against an even-pace line.">
</p>

## What it tells you

Open it for three seconds and you know:

- **What you can use now.** The headline names the apps that are ready. An app counts as
  ready only on a fresh reading that confirms it.
- **When the rest are back.** The next reset is named under the headline, and *All resets*
  lists every one in order, with the ones that restore access first.
- **What is running tight.** Every limit is shown as what is *left*. A meter takes colour
  only at 30% or less (low) and 10% or less (critical).
- **Whether your pace will last.** A tick on each meter marks where an even burn would
  leave you now. The detail screen says it in words ("On pace · 20% left, 22% expected"),
  gives a daily budget to the reset ("About 12% a day until reset"), and draws what was
  left at each check against an even-pace line.
- **What a limit actually blocks.** A model's own limit running out (Claude's Fable weekly)
  leaves the other models available. One Antigravity pool running out leaves the other
  usable. An account-wide limit blocks the app until it resets.
- **What else you hold.** Codex credits and spare limit resets, with when the first
  expires and whether the limit resets on its own before then.

The tray icon is a small vessel filled with the share of your tracked apps that are ready:
full when all are, empty and red when none is, with a dot when something could not be
checked.

## How it reads your usage

Sisa reads each app through its **official command-line tool**. You sign in through that
tool. Sisa never signs in for you and never reads browser cookies.

| App | How | Notes |
|---|---|---|
| Claude | `claude -p "/usage"` | The report `/usage` shows in Claude Code. Sisa does not read or reuse Claude's sign-in tokens. |
| Codex / ChatGPT | `codex app-server`, method `account/rateLimits/read` | The Codex CLI makes the request. Sisa never opens Codex's sign-in file. |
| Antigravity | `agy -p "/usage" --output-format json` | Reports the Gemini and the Claude and GPT pools. The CLI starts its configured MCP servers during a check. |
| Grok | `grok agent stdio`, method `x.ai/billing`; otherwise the billing endpoint the CLI itself calls | Grok CLIs without that method are read from the endpoint with the sign-in the CLI saved: one GET, redirects refused, the token never stored or logged. |

- **Checking is free, and Sisa proves it where the CLI says.** Claude Code and Antigravity
  state how many model turns and tokens a read used. If that is ever not zero, Sisa throws
  the reading away and stops checking that app on its own until you ask again.
- **Nothing is collected.** No account, no analytics, no servers of Sisa's. Readings stay
  in `%APPDATA%\io.github.faisalmahdy.sisa`.
- An app whose CLI is not installed is listed as "Not set up" and left out of the count.
  Turn any app off under Settings.

## Honest numbers

Sisa would rather show nothing than a figure that is no longer true.

- A reading whose check failed, or that is more than 15 minutes old, is drawn dimmed and
  labelled with its age. It cannot make an app count as ready.
- A figure whose reset time has passed is hidden: the allowance it described is gone.
- A failed check keeps the last good reading and says what went wrong and what to do.
- Credits are shown as a balance, never as a percentage or as time left. No provider says
  what a credit buys.

## Requirements

- Windows 10 or 11 with the WebView2 runtime (included in Windows 11).
- The official CLI of each app you want tracked, signed in: `claude`, `codex`, `grok`, `agy`.

## Build from source

Needs a Rust toolchain.

```sh
cargo test --workspace
cargo build -p sisa --release --features custom-protocol
target/release/sisa.exe            # lives in the tray
target/release/sisa.exe --pin      # open the flyout and keep it open
```

On a PC without the Windows SDK, or with a space in the path to the project (for example
`C:\Users\First Last`), use the script instead. It builds with the GNU toolchain and MinGW
when `C:\mingw64` exists, and puts build output in `C:\sisa-target`, because MinGW's resource
compiler cannot work under a path with a space:

```powershell
scripts\build.ps1          # release build
scripts\build.ps1 test     # tests
scripts\build.ps1 run      # build, then open the flyout
```

A GNU-toolchain build needs `WebView2Loader.dll` beside `sisa.exe`; the build puts it there.

To see what Sisa would show for its saved readings without opening it:

```sh
cargo run -p sisa-core --example view -- "%APPDATA%\io.github.faisalmahdy.sisa\state.json"
```

Layout:

| Path | What it is |
|---|---|
| `crates/core` | The usage model, one parser per provider, pace maths, and the rules and wording for what may be shown. Pure Rust, no I/O, tested from captured answers. |
| `app/src-tauri` | The Windows app: runs the CLIs with a deadline, checks each provider independently, keeps readings and history, draws the tray icon, hosts the flyout. |
| `app/ui` | The flyout: plain HTML, CSS and JavaScript, no build step. |

## Roadmap

- Notifications: when an app's limit is reached, and "tell me when it is back".
- An Android companion that shows what the PC reads, synced privately over Tailscale.
- Forecasts from recorded history, once there is enough of it to be honest about.
- More providers: Cursor, GitHub Copilot, OpenCode.

## Credits and licence

Sisa is a Rust rewrite for Windows of ideas from [Headroom](https://github.com/kylezantos/headroom)
by Kyle Zantos, a macOS and iOS app. It is an independent project with its own name and
icon, and is not affiliated with or endorsed by Headroom or its maintainer. See
[NOTICE.md](NOTICE.md).

Licensed under the [GNU General Public License v3.0](LICENSE).

Claude, Codex, ChatGPT, Grok, Gemini and Antigravity are trademarks of their owners. Sisa is
not affiliated with any of them.
