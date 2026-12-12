# Sisa

**How much of your Claude subscription is left, and when does it come back?** Sisa answers
that from the Windows system tray: every limit Claude Code reports, what remains of each,
and when it resets.

*Sisa* is Indonesian for "what's left", as in *sisa kuota*.

This first version covers **Claude on Windows**. Other providers, an Android companion and
sync over Tailscale are planned; see [Roadmap](#roadmap).

<p align="center">
  <img src="docs/flyout-dark.png" width="384" alt="The Sisa flyout in dark mode, with sample data: Claude's weekly limit at 38% left and the Fable weekly limit at 23% left, each with a meter, a pace tick and a reset time, above Claude Code's breakdown of what the usage went on">
</p>

## What it shows

- **A tray icon you can read at a glance.** A small vessel that drains as your tightest limit
  is used up. It stays neutral while you have plenty and takes colour only when a limit is
  low (30% or less) or critical (10% or less).
- **Every limit, in "left".** The weekly allowance, each per-model weekly limit and the 5-hour
  session when Claude Code reports one, each with a meter, its reset time and a countdown.
- **A pace mark.** A tick on each meter shows where an even burn would leave you right now.
  The bar reaching past the tick means you have more left than an even pace would. Sisa says
  so in words only when you are using a limit faster than that.
- **What it went on.** Claude Code's own breakdown of the last 24 hours and 7 days: requests,
  sessions and what contributed most.

## How it reads your usage

- **Through the official CLI only.** Sisa runs `claude -p "/usage"`, the same report you get
  by typing `/usage` in Claude Code. You sign in through Claude Code; Sisa never signs in for
  you, never reads or reuses Claude's sign-in tokens, and never reads browser cookies.
- **Checking is free, and Sisa proves it each time.** The CLI's answer states how many model
  turns and tokens the read used. If that is ever anything but zero, Sisa discards the
  reading and stops checking on its own until you ask again.
- **Nothing leaves your computer.** No account, no analytics, no servers. Readings are kept
  in `%APPDATA%\io.github.faisalmahdy.sisa`.

## Honest numbers

Sisa would rather show nothing than a figure that is no longer true.

- A reading whose check failed, or that is more than 15 minutes old, is drawn dimmed and
  labelled with its age.
- A figure whose reset time has passed is hidden: the allowance it described is gone.
- A failed check keeps the last good reading and says what went wrong and what to do.

## Requirements

- Windows 10 or 11 with the WebView2 runtime (included in Windows 11).
- [Claude Code](https://claude.com/claude-code) installed and signed in with a subscription.

## Build from source

Needs a Rust toolchain.

```sh
cargo test                                             # core rules and tray drawing
cargo build -p sisa --release --features custom-protocol
target/release/sisa.exe                                # lives in the tray
target/release/sisa.exe --pin                          # open the flyout and keep it open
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

To build the installer, install the Tauri CLI (`cargo install tauri-cli --version "^2"`) and
run `cargo tauri build` in `app/src-tauri`.

Layout:

| Path | What it is |
|---|---|
| `crates/core` | The usage model, the Claude report parser, pace maths and the rules for what may be shown. Pure Rust, no I/O, tested from captured reports. |
| `app/src-tauri` | The Windows app: runs the CLI with a deadline, keeps readings, draws the tray icon, hosts the flyout. |
| `app/ui` | The flyout: plain HTML, CSS and JavaScript, no build step. |

## Roadmap

- More providers (Codex, Grok, Antigravity), each read through its official CLI.
- An Android companion that shows what the PC reads, synced privately over Tailscale.
- A burn history chart. Sisa already records readings in `history.jsonl` for it.
- Alerts when a limit runs low or refills.

## Credits and licence

Sisa is a Rust rewrite for Windows of ideas from [Headroom](https://github.com/kylezantos/headroom)
by Kyle Zantos, a macOS and iOS app. It is an independent project with its own name and
icon, and is not affiliated with or endorsed by Headroom or its maintainer. See
[NOTICE.md](NOTICE.md).

Licensed under the [GNU General Public License v3.0](LICENSE).

Claude and Claude Code are trademarks of Anthropic. Sisa is not affiliated with Anthropic.
