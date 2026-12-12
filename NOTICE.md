# Notices

Sisa is licensed under the GNU General Public License v3.0 (see `LICENSE`).

## Headroom

- Upstream: https://github.com/kylezantos/headroom
- Licence: GPL-3.0
- Copyright: Kyle Zantos and Headroom contributors

Sisa is a derivative work. It was written in Rust for Windows after reading Headroom's
source, and it carries over Headroom's approach rather than its code:

| Sisa file | What it takes from Headroom |
|---|---|
| `crates/core/src/claude.rs` | How the Claude Code `/usage` report is read: the CLI arguments, and matching on the report's stable wording ("N% used", "resets …", the window labels) from `Sources/HeadroomCore/Providers/ClaudeUsageParser.swift` and `ClaudeUsageCLIProbe.swift` |
| `crates/core/src/view.rs` | The rules that a stale reading is dimmed and dated and that a figure past its reset is hidden, described in `docs/how-it-works.md` |
| `app/src-tauri/src/exec.rs` | Running the CLI with a hard deadline and killing its whole process tree |

The Headroom name and app icon are not licensed under the GPL and are not used here. Sisa
has its own name and icon and does not suggest it is Headroom or made by its maintainer.
