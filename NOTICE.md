# Notices

Room Left is licensed under the GNU General Public License v3.0 (see `LICENSE`).

## AI product logos

Room Left bundles these first-party images in `app/ui/logos`, the Android
drawable resources and the iPhone app's asset catalog to identify the apps
whose usage it displays.
The marks belong to their respective owners.
Room Left is independent and does not claim their endorsement.

| Product | Original image |
|---|---|
| [Claude](https://claude.com/) | [Anthropic site icon](https://claude.com/icon.svg) |
| [Codex](https://openai.com/codex/) | [OpenAI app icon](https://images.ctfassets.net/kftzwdyauwt9/YgXvGzKvVcDvpJGOFyroe/777616dd860276400c9c955688dce373/codex-app.png.png?w=128&fm=png) |
| [Grok](https://grok.com/) | [Grok touch icon](https://grok.com/images/apple-touch-icon.png) |
| [Google Antigravity](https://antigravity.google/press/) | [Google full-color icon](https://antigravity.google/assets/image/brand/antigravity-icon__full-color.svg) |
| [Higgsfield](https://higgsfield.ai/) | [Higgsfield's GitHub organization icon](https://avatars.githubusercontent.com/u/146205480?v=4&s=96) |

## Headroom

- Upstream: https://github.com/kylezantos/headroom
- Licence: GPL-3.0
- Copyright: Kyle Zantos and Headroom contributors

Room Left is a derivative work. It was written in Rust for Windows after reading Headroom's
source, and it carries over Headroom's approach rather than its code:

| Room Left file | What it takes from Headroom |
|---|---|
| `crates/core/src/claude.rs` | How the Claude Code `/usage` report is read: the CLI arguments, and matching on the report's stable wording ("N% used", "resets …", the window labels) from `Sources/HeadroomCore/Providers/ClaudeUsageParser.swift` and `ClaudeUsageCLIProbe.swift` |
| `crates/core/src/grok.rs` | The two routes to Grok's billing usage (the CLI's `x.ai/billing` method, then the billing endpoint with the CLI's own sign-in), the request headers and the reading of the answer, from `Sources/HeadroomCore/Providers/GrokUsageSource.swift`, `GrokProvider.swift` and `GrokDTOs.swift` |
| `crates/core/src/antigravity.rs` | Reading `agy -p "/usage" --output-format json` and refusing an answer that does not prove it used no model turn, from `Sources/HeadroomCore/Providers/AntigravityUsageSource.swift` and `AntigravityDTOs.swift` |
| `crates/core/src/codex.rs` | Naming a Codex window by its own length instead of its slot, from `CodexWindowClassifier` in `Sources/HeadroomCore/Providers/UsageDTOs.swift`. Room Left reads Codex through the CLI's app server, which Headroom does not |
| `crates/core/src/view.rs` | The rules that a stale reading is dimmed and dated and that a figure past its reset is hidden, described in `docs/how-it-works.md` |
| `app/src-tauri/src/exec.rs` | Running the CLI with a hard deadline and killing its whole process tree |

The Headroom name and app icon are not licensed under the GPL and are not used here. Room Left
has its own name and icon and does not suggest it is Headroom or made by its maintainer.

The selectable Bars, Blocks and Compact views draw on the interaction demonstrated
at https://headroom.day/. The website's published JavaScript was inspected locally
with Morluto's REA (https://github.com/morluto/rea). Room Left implements its own
rendering and does not bundle the demo, its artwork or REA.
