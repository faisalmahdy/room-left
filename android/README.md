# Room Left for Android

Track subscriptions over Tailscale, even when your laptop is off. Your provider logins stay on the Linux host. Phone memory and storage work offline.

**New in 0.3.9** · Choose one of [five designs](#designs) for the Overview widget: Board, Dials, Fuel, Tiles or Headline. Each one recommends an account or flags what needs attention, shows your quotas and devices, and adds **Today** and **Next 7 days** as it grows taller.

**[Download the Android 0.3.9 preview](https://github.com/faisalmahdy/room-left/releases/download/android-v0.3.9-preview/RoomLeft-Android-0.3.9-preview.apk)** · [APK SHA-256](https://github.com/faisalmahdy/room-left/releases/download/android-v0.3.9-preview/SHA256SUMS.txt) · [Linux installer](https://github.com/faisalmahdy/room-left/releases/download/android-v0.3.3-preview/RoomLeft-Server-0.3.3.sh) · [Server checksums](https://github.com/faisalmahdy/room-left/releases/download/android-v0.3.3-preview/SHA256SUMS.txt)

**Already using Room Left?** [Check your build before uninstalling](#install-on-your-phone). The 0.3.8 preview and the 0.3.7 redesign test build update directly to this preview.

<p align="center">
  <img src="app/src/main/res/drawable-nodpi/overview_widget_preview.png" width="320" alt="Room Left in light glass with sample readings">
  <img src="app/src/main/res/drawable-night-nodpi/overview_widget_preview.png" width="320" alt="Room Left in dark glass with sample readings">
</p>

## Install on your phone

Use Android 8 or later (ARM64 or x86-64). Open the dashboard to see which build you have.

- **First install** — Open the APK and tap **Install**.
- **0.3.8 preview or the 0.3.7 redesign test** — The bottom bar has **Glance**, **Limits**, **Devices**, **Dates** and **Settings**. Open the APK and tap **Update** to keep your connection, local data and widgets.
- **Original 0.3.7 preview or earlier** — The old dashboard has no bottom bar. Android requires a fresh install because the signing certificate changed. **Uninstalling erases local data.** Save your server address, notes and subscription dates first. Then uninstall Room Left, install the APK, reconnect and add your widgets again.

After installation, check for **0.3.9-preview** at the bottom of **Settings**. If you installed the 0.3.9 widget designs test build, you already have this version. After a successful sync with a compatible host, the server version appears there too.

Choose **Explore sample readings** to try the dashboard offline. For live readings, use **Connect server** and enter the address printed by the Linux installer. The public APK comes with an empty server address. If you already have a server, see [Multiple subscriptions](#multiple-subscriptions) to upgrade it in place.

## What to look for

<p align="center">
  <img src="../docs/android-overview.png" width="320" alt="Glance with one sentence on what to use first, a row per subscription and device, today's resets on a line and the next seven days">
  <img src="../docs/android-devices.png" width="320" alt="Devices preview showing a phone with low storage, the sharing switch and a Linux server">
</p>

- **Devices** shows this phone's available memory and internal storage. Tap a device for details. Open Android’s Apps or Storage settings for a closer look. Other devices’ running apps stay private.
- **Glance** is the home screen. One sentence says what to use first or what needs you. Below it, every subscription is a row with what is left and when it resets, and every device you choose is a row with CPU, free RAM and free disk. Tap a subscription to open its limits in place or a machine to open Devices. Tap the refresh icon to check both sections.
- **Today** puts the resets, returns and expiring reset credits of the next 24 hours on one line, in the phone’s local time. **Next 7 days** marks the days a weekly limit refills or a plan renews or ends. Tap a day to read what happens.
- **CPU** comes from computers running a server or desktop app that reports it. Phones report none, and the figure disappears once a reading is old.
- The bar at the bottom opens **Limits** with every quota as a card, **Devices**, **Dates** and **Settings**. **Sync now** on Limits checks subscriptions alone.
- **Next 24h** on Limits lists the same events with **Copy status** for a short summary. The summary leaves out nicknames, balances and notes.
- **History** opens the selected quota. The mark on each bar and the dashed line in the chart show an even pace. For exhausted quotas the bar shows how much of the quota window has passed. Tap another quota to compare.
- **Forecasts** compare your recent usage with your average across the current window. The shaded area shows the range between those two projections. Room Left needs fresh readings spanning at least 15 minutes for a five-hour session, or six hours for a week. It also waits for the first 5% of the window to pass. A missing window, a reset or too little history can leave the chart without a forecast.
- **Hold my place** lets you leave a short private note on a blocked subscription. Select **Notify me** to request a generic alert after a fresh sync confirms the account is usable again. Android may delay background sync. Notes stay off the widget, server and notification. A returned note expires after a day.

The phone keeps up to 145 numeric samples per quota in its current reset window. A different host, a different slot or nickname, removal or a confirmed sign-out starts fresh. Use a new slot for a different subscription. The phone cannot distinguish a silent account swap under the same slot and nickname. Disconnecting clears local notes and readings.

## Install on Omarchy or another Linux host

The [Linux installer](server/install.sh) adds a background service that supplies readings to the Android app. The Windows `.exe` and Android `.apk` run on their respective devices. Run the examples below from the root of this source checkout. For a current self-contained installer, replace `android/server/install.sh` with its downloaded filename.

Use a trusted, single-user Linux machine running Python 3.10+, systemd user services and Tailscale. The server and phone must be untagged devices owned by the same Tailscale user. Enable MagicDNS and HTTPS in your tailnet. [Tailscale Serve](https://tailscale.com/docs/features/tailscale-serve) adds the caller identity. [HTTPS certificates](https://tailscale.com/docs/how-to/set-up-https-certificates) record the machine’s DNS name in public certificate logs. The quota feed stays private.

1. For subscription checks, sign in to the CLIs you want to monitor as the **regular Linux user** running the service. Confirm each works from that user’s shell. The phone never needs your AI passwords, API keys or browser cookies. If you already have a managed service, use [the upgrade command](#multiple-subscriptions) to preserve your configuration.
2. For a new installation, run the following as your regular user, without `sudo`. Remove any providers you do not want to check.

```sh
sh android/server/install.sh --providers codex,claude,grok,antigravity
```

   For capacity alone, use `sh android/server/install.sh --devices-only` and skip CLI sign-in. To build the installer, run `python3 -I android/server/bundle.py RoomLeft-Server-0.3.4.sh`.

3. The installer adds the `room-left.service` user service and configures private HTTPS on port 8443. It requires permission to use Tailscale Serve. Do not run the installer with sudo. Check `systemctl --user status room-left` and `tailscale serve status`. For startup before a user logs in, check `loginctl show-user "$USER" -p Linger`. If needed, the host administrator can enable lingering for that user.
4. Connect the phone to Tailscale. Tap **Connect server**, enter the printed `machine.network.ts.net:8443` address and tap **Connect and sync**. Once the home screen opens, tap **Settings → Add a widget** or use the launcher’s widget picker. Resize for the detailed view. Sample mode works without a server and never populates the widget.

## Higgsfield credits

Use the 0.3.1 or newer app and server. Install the [official Higgsfield CLI](https://github.com/higgsfield-ai/cli) on the Linux host. As the same user who runs Room Left, sign in there and approve the CLI in the browser. For an existing subscription server, run these commands from the source checkout.

```sh
higgsfield auth login
sh android/server/install.sh --upgrade --enable-higgsfield
```

The upgrade adds Higgsfield to the enabled providers, backs up changed files and preserves the existing accounts and Tailscale connection. With a standalone installer use its filename in place of `android/server/install.sh`. On a new server, include `higgsfield` in the `--providers` list.

Tap **Sync now** on Android. The **Higgsfield** card shows the plan when recognized, remaining credits and the time of the server check. If you have several workspaces, select one in the CLI. Room Left reads only the selected or sole workspace. The server sends no workspace names, IDs or credentials to Android. The widget shows credits without a percentage. Higgsfield has no quota window, so it stays out of the ready count and forecasts.

After a sign-in or workspace change, tap **Sync now** in manual mode. On an automatic server, restart the service to check immediately. A saved balance is marked **Saved** when a check fails or gets old. Signing out, losing the CLI or needing to select a workspace clears that balance on the next successful sync with the server.

## Subscription dates

<p align="center">
  <img src="../docs/android-subscriptions.png" width="420" alt="Example AI widget with two Codex accounts, Higgsfield credits and upcoming subscription dates">
</p>

Open **Dates** and choose a plan, or tap **Set date** on its card in **Limits**. Choose **Renews monthly** or **Ends on a date**, select the date and tap **Save**. Each slot has its own date. A plan that renews on the 31st uses February’s last day and returns to the 31st in March. Fixed end dates stay visible after they pass. Quota resets and expiring reset credits have their own schedule.

Editing a date works offline and never requests a provider check. Phone dates stay in app-private storage and take priority over server dates. Tap the saved date to edit it, clear it or use the server date again. Changing or disconnecting the server clears the dates on the phone.

Optionally, an owner can set a default on a 0.3.3 Linux server. Use the provider ID for a primary account and `provider-slot` for an extra account. These examples set two dates and remove the second one.

```sh
python3 -I ~/.local/share/room-left/accounts.py set-date higgsfield monthly 2027-01-31
python3 -I ~/.local/share/room-left/accounts.py set-date codex-work ends 2027-05-08
python3 -I ~/.local/share/room-left/accounts.py clear-date codex-work
```

The server stores these optional defaults under `~/.local/state/room-left/` as `<account>.subscription` files. Connected phones receive them on the next sync. The server has no network endpoint for writing dates.

## Refresh settings

In **Settings → Refresh**, set subscription and device updates separately. A switch takes effect as soon as you flip it. Both switches start off, including after an upgrade from 0.3.1. The old phone schedule only read saved results. Enable it again if you want the phone to request fresh checks. Turning off both cancels the phone's background sync job.

- **Sync now** requests a check from a manual server running 0.3.2 or later. Simultaneous requests and taps within 30 seconds of completion share a result. Older servers and hosts in automatic mode supply their latest snapshot.
- **Auto-refresh subscriptions** requests updates on open, every five minutes while visible and about every 15 minutes in the background. Android may delay background jobs. This switch can trigger checks even when the server has no schedule of its own.
- **Devices → Check now** checks this phone and your connected server. The phone shares capacity only with **Share this phone’s capacity** enabled. **Auto-refresh devices** updates the Devices screen every 12 seconds. With sharing also on, the phone reports while the main app is visible and during Android’s periodic job. Device checks never call subscription providers.

A new Linux installation waits for Android requests. Upgrading with `--upgrade` alone keeps the existing mode. Version 0.3.1 checked automatically. To switch modes on a managed server, run one of these commands as the original user.

```sh
# Wait for requests from Android 0.3.2 or later
sh android/server/install.sh --upgrade --manual

# Alternatively, let the host check subscriptions every five minutes
sh android/server/install.sh --upgrade --automatic
```

For fully manual operation, turn both phone switches off and select `--manual` on the host. Update the APK before switching the host to manual. Older clients can read snapshots but cannot start a check.

## Multiple subscriptions

The Android preview and Linux reader support **four extra subscriptions
in total** across Codex, Claude, Grok and Antigravity, in addition to the
primary sign-in for each enabled provider. Windows and Linux each use their
own sign-ins. Choose the same nicknames on both to make accounts easy to recognize.

For an existing service, run the upgrade as the same Linux user, without sudo.
This keeps the owner, enabled providers, Tailscale route and existing
accounts. When the reader changes, the installer backs up its previous Python
files under `~/.local/share/room-left/before-upgrade-*`. Check any local
customizations before upgrading. For a new server, use the current installer
with `--providers` as described above.

```sh
sh android/server/install.sh --upgrade
```

Run **only the commands for the subscriptions you want to add** on Linux.
In these examples, `work` is a stable slot name and `Work` is the nickname
shown on the phone. Use short names without emails or other private details.
The same slot can be used under different providers. Codex remains the
default when you omit `--provider`.

```sh
python3 -I ~/.local/share/room-left/accounts.py add work Work
python3 -I ~/.local/share/room-left/accounts.py add work Work --provider claude
python3 -I ~/.local/share/room-left/accounts.py add work Work --provider grok
python3 -I ~/.local/share/room-left/accounts.py add work Work --provider antigravity
```

Follow the provider's sign-in prompt and select the extra subscription.
Keep sign-in codes private. Antigravity needs `agy` 1.5.16 or later and a
fresh profile that supports isolated file storage. Only Codex supports
linking an existing additional login with `add office Office --home "$HOME/path/to/second-codex-home"`.
Use a separate directory owned by the service user.

Each change restarts the active Room Left reader. After its first check, tap
**Sync now** on Android. The feed carries nicknames, slot names and filtered
readings. Login files stay on the server.

To manage a provider, use the same `--provider` on each command. For example,
to label the original Claude account and rename the second one, run

```sh
python3 -I ~/.local/share/room-left/accounts.py rename default Personal --provider claude
python3 -I ~/.local/share/room-left/accounts.py rename work Studio --provider claude
python3 -I ~/.local/share/room-left/accounts.py list --provider claude
```

Use `login work --provider claude` to renew the sign-in, or `remove work --provider claude`
to stop tracking it. Removal preserves the CLI profile on the server. Choose a
new slot for a different subscription.

## What updates

| Account | Server command | Information |
|---|---|---|
| Codex | `codex app-server` | Limits, usage credits, reset credits, expiry times and reported workspace spending restrictions |
| Claude | `claude -p "/usage"` | Session and weekly limits plus the billing source when reported |
| Grok Build | `grok agent stdio` | Billing period quota, prepaid balance and reported extra spending through `_x.ai/billing` or legacy `x.ai/billing` |
| Antigravity | `agy -p "/usage" --output-format json` | Model group quotas. Enabling this check can start MCP servers configured in the CLI |
| Higgsfield | `higgsfield workspace list --json --no-color` | Remaining credits and plan for one workspace |

The server uses one private working directory at `~/.local/state/room-left/claude-work` for Claude checks to avoid creating a new project on every check. Existing Claude project records are left alone.

Only enable tools you trust and have tested. On Linux, the Claude Console balance and manually synced Claude reset tickets from Windows are unavailable. In automatic mode, missing or signed-out tools retry in 30 minutes. In manual mode, tap **Sync now** after signing in. If the CLI directory has changed, rerun the installer to refresh its PATH.

- A reported model turn, cost or token use pauses only the affected account across restarts. After verifying the CLI’s usage command is free, remove its pause file from `~/.local/state/room-left` and restart the service. For example, `claude.paused` belongs to the primary Claude login and `claude-work.paused` to its work profile.
- The dashboard shows when each provider was checked. Readings older than 15 minutes and failed checks do not count as ready. Expired quotas disappear on refresh.

## Home screen widget

### Overview widget

Long-press the home screen, open **Widgets** and add **Room Left · Overview**. You can also tap **Add widget → Overview · AI and Devices** in the app. The existing AI and Devices widgets are still available.

The widget opens with the same sentence as the app: the account to use first, or the one thing that needs you. Tap the sentence to open what it names. Below it are the same rows as the home screen.

- **AI** shows what is left and when it resets. An account that is out reads **Out**, with the time it comes back and a bar for how much of the wait has passed. The account to use first has a soft highlight. Claude follows your weekly display preference. Higgsfield shows credits without inventing a percentage.
- **Devices** shows free RAM and disk in GiB. A **CPU** column appears when one of the rows shown reports it. Disk figures use the drive with the least space available as a percentage of capacity.
- A subscription below **10% left** and a RAM or disk reading below **20% available** stand out in color.

Stretch the widget vertically to see more. Rows come first. A taller widget adds **Today**, a line of the next 24 hours with a pin for each reset, return and expiring reset credit. Taller still adds **Next 7 days**, with a logo on each day a long window refills or a plan renews or ends. A band with nothing to show takes no space.

The widget shows clock times where the app counts down, because Android may delay redrawing it while asleep. Only fresh readings count as current. AI readings age out after 15 minutes and device readings after 45 seconds. Saved values remain visible with a label. When every AI reading is a saved one and nothing else needs you, the sentence says **Saved readings**.

Tap the circular arrows in the upper-right corner to stay on your home screen. Room Left measures this phone, reads the latest reports from your chosen computers and checks subscriptions in the background. You can see the phone reading while the server finishes. The line under the sentence shows **Checking…** until the check ends, then the time of the last AI check. If the server is unavailable, the widget keeps the saved values and shows **AI · Retry**. Reconnect Tailscale and tap the arrows again.

The button works in manual mode. It never uploads phone readings or changes your [automatic refresh settings](#refresh-settings). Tap a subscription, a pin or a day to open that account, and a device row to open **Devices**. The same [device selection](#devices-widget) and [custom names and icons](#customize-a-device) apply to both widgets and the app overview.

#### Designs

The Overview widget comes in five designs that show the same readings. Tap **Style** in the app, or long-press the widget and open its settings. Pick one under **Overview widget design** and tap **Apply to all widgets**. The choice covers every Overview widget on this phone. The AI and Devices widgets keep their own look.

<p align="center">
  <img src="../docs/android-widget-designs.png" width="900" alt="The five Overview widget designs side by side: Board, Dials, Fuel, Tiles and Headline">
</p>

- **Board** is the default: the sentence, then a row for each account and device.
- **Dials** draws each account as a ring of what is left. The smallest size lines the rings up in one strip.
- **Fuel** draws each account as a bar filled with what is left, and each device’s RAM and disk as small gauges.
- **Tiles** gives each account and device a tile. At the smallest size the account to use first becomes one solid tile with the others beside it.
- **Headline** sets the sentence large and lists accounts, devices and the next few events as small print.

Every design leads with what to use first, keeps the refresh arrows, adds **Today** and **Next 7 days** as it grows taller, and opens what you tap. What else fits depends on the widget’s size.

### Devices widget

The former **Room Left · Phone** widget updates in place as **Room Left · Devices**. Your phone always appears first. It works offline and starts with no other devices selected.

1. To add other devices, connect to your Room Left server over Tailscale and tap **Devices → Check now** in the app. This uses the dashboard’s existing sharing setting.
2. Tap **Widget devices**, select the machines in the order you want, and tap **Save**. Uncheck a machine to remove it from the overview and widgets. The full Devices screen stays available.
3. If you don't have the widget yet, long-press the home screen, open **Widgets**, and add **Room Left · Devices**. Resize it vertically for more rows. Tap the page number to cycle through your selection.

Tap **Check now** on the widget to check this phone and fetch the selected devices’ last reported readings. This button never uploads phone measurements or checks AI accounts. A server running 0.3.3 already supports the widget.

The bars show the percentage free. Each remote row highlights the drive with the lowest percentage free. Taller layouts can show how much free RAM and storage changed from the previous phone check. Tap the widget body for **Devices** and expand **This phone** for **Apps** or **Storage settings**.

Device choices stay on this phone, separate from the dashboard list. Widget snapshots include only the selected peers’ names, IDs, operating systems, status, timestamps, RAM and one drive. Room Left discards old remote readings after 24 hours when next loaded. Removing the last widget clears its readings. Changing or disconnecting the server clears the selection.

<p align="center">
  <img src="app/src/main/res/drawable-nodpi/phone_widget_preview.png" width="320" alt="Devices widget with sample RAM and storage for a phone and selected computers">
  <img src="app/src/main/res/drawable-night-nodpi/phone_widget_preview.png" width="320" alt="Devices widget in dark glass">
</p>

### Customize a device

1. Open **Devices** or tap the body of the Devices widget. Tap **Check now** to find computers that are not already listed.
2. Tap a device icon with a pencil, or expand its card and tap **Edit name and icon**. You can also edit your phone and saved widget devices offline.
3. Enter an optional display name of up to 32 characters. Pick one of 14 icons and six colors. Tap **Save changes** to update the dashboard, widget and device picker.

The dashboard keeps each computer’s original Tailscale name under your nickname. **Auto** follows the device type and **Theme** follows your palette. **Reset** previews the original settings. Tap **Save changes** to apply them or **Cancel** to keep your last saved choices.

These choices stay on this phone. Editing a name or icon never sends a report or changes a Tailscale device. Other computers and Windows nicknames are unaffected. Switching or disconnecting the server clears its device overrides and keeps this phone’s appearance.

<p align="center">
  <img src="../docs/android-device-editor.png" width="302" alt="Android device editor with a live preview, original Tailscale name, laptop icon and blue accent">
</p>

### Widget style and subscriptions

Tap **Style** below the overview or open the widget’s settings from a supported launcher. Choose from 15 palettes for the dashboard and widget. Under **Overview widget design**, pick one of the [five designs](#designs). Enable **Separate light and dark palettes** to pair different palettes. **System** follows the phone’s theme. **Light** and **Dark** stay fixed. Turn off **Glass background** for an opaque surface. The preview uses saved readings. Tap **Apply to all widgets** to save the app and widget colors on this phone. Android 8–11 uses a neutral widget background. Android 12 and newer can tint the background with the palette. The translucent finish lets wallpaper show through without reading or blurring it.

On the **AI widget**, tap the circular arrows to refresh subscriptions on the home screen. Look in the header or along the right edge on compact layouts. The icon appears after you connect your server. A second tap while a check is running shares the same request.

Long-press the widget and drag its edges to change the layout. Small layouts show each logo with remaining quota or Higgsfield credits. Very small cells shorten credit amounts. Enlarge the widget to see names, subscription dates (↻ for renewal) and quota reset times. Tap a subscription to open its card and see the full amount.

Claude shows the **weekly allowance for all models** in the widget and the dashboard’s **Widget view**. If the weekly reading is unavailable or expired, Claude shows a dash until the next valid reading. **All quotas** keeps the session and individual models such as Fable visible. To use the lowest active Claude limit again, turn off **Settings → Claude weekly limit** and tap **Save**.

Other quota providers show their lowest unexpired allowance. Amber means 30% or less and coral means 10% or less. A dash means no active reading. A grey clock marks saved data that could not be refreshed or is over 15 minutes old. The shared time reflects the oldest reading shown. API balances and reset credits stay inside the app.

## Privacy and removal

The host binds to `127.0.0.1:38761` only. Keep this a trusted single-user machine because local processes can also reach loopback. Use only the installed Serve route. Never expose the port with Funnel or another proxy. Room Left checks the exact Tailscale login header. The subscription endpoint `GET /v1/usage` filters provider responses, caches them in memory and omits raw command output. A separate `POST /v1/usage/refresh` from a verified same-owner peer can start a check in manual mode. The phone saves normalized subscription readings and connection settings in app-private storage with backups disabled. The preview is locally signed with the Android development key. Do not distribute a private build containing your server name.

The current service also checks the HTTPS proxy's source address against Tailscale for the [private browser dashboard](../docs/devices.md#view-from-a-browser), `GET /v1/capacity` and `PUT /v1/capacity`. The server assigns the device and timestamp. It keeps the latest capacity sample per reporting device in memory for up to a day. Turning sharing off stops uploads. Changing or disconnecting the server resets consent. See [data and privacy](../docs/devices.md#data-and-privacy) for details.

Stop checks with `systemctl --user disable --now room-left.service`. Check `tailscale serve status` first. If port 8443 still belongs to this installation, remove just that route with `tailscale serve --https=8443 off`. Remove `~/.config/systemd/user/room-left.service` and `~/.local/share/room-left` and run `systemctl --user daemon-reload` to finish uninstalling. The pause markers remain by design.

## Build and test

Install JDK 21, Android SDK 36, Build Tools 36.0.0, NDK 29.0.14206865 and Rust stable. Set `ANDROID_HOME` and `JAVA_HOME`. Use the Windows GNU Rust toolchain where configured, or your normal Rust toolchain on Linux or macOS.

```sh
rustup target add aarch64-linux-android x86_64-linux-android
cargo test --locked --manifest-path android/native/Cargo.toml
python3 -B -I -m unittest discover -s android/tests
cd android
./gradlew testDebugUnitTest assemblePreview
```

On Windows use `gradlew.bat`. The preview supports Android 8+ on ARM64 and x86-64. The APK appears at `app/build/outputs/apk/preview/app-preview.apk`. To prefill a private server for personal use, pass `-ProomLeftHost=machine.network.ts.net:8443`. Run the tests with synthetic data. No tests need provider accounts.

The native bridge reuses Room Left’s GPLv3 Rust core. Android artwork comes from the existing Tide, coastline and provider assets. See [notices](../NOTICE.md) and [licence](../LICENSE).
