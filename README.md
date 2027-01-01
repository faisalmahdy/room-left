# <img src="app/src-tauri/icons/128x128.png" alt="" width="36" align="absmiddle"> Room Left for Windows, macOS and Android

**[Download Room Left 0.9.14 for Windows x64](https://github.com/faisalmahdy/room-left/releases/download/v0.9.14/RoomLeft_0.9.14_x64-setup.exe)** · [SHA-256](https://github.com/faisalmahdy/room-left/releases/download/v0.9.14/SHA256SUMS.txt) · [All releases](https://github.com/faisalmahdy/room-left/releases)

**[Download Room Left 0.9.15 for macOS](https://github.com/faisalmahdy/room-left/releases/download/macos-v0.9.15/RoomLeft_0.9.15_universal.dmg)** · Apple silicon and Intel · [Setup guide](#get-started-on-macos) · [SHA-256](https://github.com/faisalmahdy/room-left/releases/download/macos-v0.9.15/SHA256SUMS.txt)

**[Download Android 0.3.9 preview (APK)](https://github.com/faisalmahdy/room-left/releases/download/android-v0.3.9-preview/RoomLeft-Android-0.3.9-preview.apk)** · [Linux sync service](https://github.com/faisalmahdy/room-left/releases/download/android-v0.3.3-preview/RoomLeft-Server-0.3.3.sh) · [Setup guide](android/README.md) · [APK SHA-256](https://github.com/faisalmahdy/room-left/releases/download/android-v0.3.9-preview/SHA256SUMS.txt)

**Updating Android?** The 0.3.8 preview and the 0.3.7 redesign test build update in place. The original 0.3.7 preview and earlier builds require a fresh install that clears local data. [Check which build you have before uninstalling](android/README.md#install-on-your-phone).

**See which AI apps are ready and when blocked ones reset.** Room Left follows
Claude, Codex, Grok and Antigravity from the Mac menu bar, the Windows tray or a
[floating desktop widget](#desktop-widget). Each meter shows how much you
have left before a limit and when that allowance resets.

**New in Windows 0.9.14** · The [small widget that stays open](#desktop-widget) has a bar
under every CPU, memory and disk figure, and larger text. It shows this PC and your
other computers, and the time and date of the last refresh.

<p align="center">
  <img src="docs/widget-everything.png" width="348" alt="Small Windows widget with sample subscription percentages above CPU, memory and disk for two computers, each figure with a bar that shows how much is used"><br><br>
  <img src="docs/glance.png" width="375" alt="Home page reading Use Grok first, with a row for each sample subscription and device, today's resets on a 24-hour line and the next seven days">
</p>

**New in macOS 0.9.15** · The home page, [**Glance**](#desktop-widget), is laid out like the
Android app: one sentence on what to use first, a row for every subscription and
device, today's resets on a 24-hour line and the next seven days. A bar along the
bottom opens Limits, Devices, Dates and Settings.

**Subscription dates and credits** · The AI widget shows your remaining Higgsfield
credits alongside your other subscriptions. Open **AI → Dates** to set a
[monthly renewal or fixed end date](#subscription-dates) for each account.
Your dates stay on this computer.

**macOS, Windows and Android** · [See your remaining Higgsfield credits](#higgsfield-subscription-credits)
and [check RAM and disk space across your Tailscale devices](docs/devices.md).

<p align="center">
  <img src="docs/overview.png" width="375" alt="Room Left showing remaining quotas and reset times for four apps with sample readings">
  <img src="docs/compact.png" width="375" alt="Light theme with sample Claude API credits, Codex usage credits and Grok prepaid balance">
</p>

<a id="memory-and-storage"></a>

## CPU, memory and storage

Choose **Devices** on the dashboard or floating widget. Click **Check now**
or press **⌘R** on Mac or **F5** on Windows. The ring shows CPU use across
all cores on this computer. The widget also shows available RAM and the
drive with the lowest percentage free.

<p align="center">
  <img src="docs/mac-devices-widget.png" width="416" alt="Mac widget with sample CPU, RAM and free storage alongside three personal devices">
  <img src="docs/mini-devices.png" width="416" alt="Windows widget with sample CPU use, available memory, two drives and the apps using the most memory and CPU">
</p>

Expand the widget for the full dashboard. Under **Top apps**, click **CPU** or
**Memory** to see which apps are using the most. Select a device for every
reported drive, reserved space, swap and a short RAM history when available.
**Low** uses recent readings only.

Open **My devices** to change a name, icon or color. You can also
[choose devices from Tailscale](docs/devices.md#choose-your-devices).
Macs with a server already connected keep showing their previous devices
until you start a personal list. Sharing starts off disabled on new installs.
Refreshing the widget never uploads capacity.

Local readings work offline. For other machines, connect one private Linux
server and turn on sharing on each device you want to monitor. Tailscale
provides device discovery and access control. Each device measures its own
capacity. Choose **Copy dashboard link** to [view readings in a browser](docs/devices.md#view-from-a-browser)
on your other devices. [Set up the server, Mac and Linux reporter, Android, or iPhone and iPad](docs/devices.md).

## Android preview

The [Android app and home screen widget](android/README.md) can track Claude,
Codex, Grok Build and Antigravity while your computer is off. They
sync over Tailscale with a Linux host running the signed-in command-line
tools. Android and the desktop apps share the Rust quota readers and forecasting logic.

**New in Android 0.3.9** · Choose one of [five designs](android/README.md#designs)
for the Overview widget: Board, Dials, Fuel, Tiles or Headline.

**Glance** and the [Overview widget](android/README.md#overview-widget)
tell you which account to use first or what needs attention. See AI quotas, device
CPU, free RAM and disk space in one place. Stretch the widget to see **Today** and
**Next 7 days**. Tap the refresh arrows to check both sections without opening the app.
[Choose devices](android/README.md#devices-widget) and [customize their names, icons and colors](android/README.md#customize-a-device).

The AI widget shows [Higgsfield credits](android/README.md#higgsfield-credits)
alongside the other AI subscriptions. Tap **Dates** to set a
monthly renewal or a fixed end date for each account. Make the widget taller
to see those dates on your home screen.

Tap **Limits → Sync now** to check subscriptions or **Devices → Check now** for
memory and storage. You can [choose separate refresh settings](android/README.md#refresh-settings)
on the phone and Linux server.

Install the APK on an Android 8+ phone with a 64-bit processor. Explore sample
readings immediately or [set up live sync](android/README.md#install-on-omarchy-or-another-linux-host)
on an always-on Linux host. For multiple accounts, [upgrade the sync service in place](android/README.md#multiple-subscriptions).

## iPhone and iPad

The [iPhone and iPad app](ios/README.md) has the same **Glance** as Android:
which account to use first, a row for every subscription and device, today's
resets and the next seven days. **Limits**, **Devices**, **Dates** and
**Settings** sit in the tab bar. It reads the same Linux host over Tailscale and
shares the Rust quota readers with the other apps. There is no App Store
build. You build and sign it yourself in Xcode, or sign the unsigned build
from this repository's checks with your own Apple Account.

## Get started on macOS

Room Left runs on macOS 14.5 or later, on Apple silicon and Intel Macs.

1. If upgrading, quit Room Left from its menu bar icon first.
   [Download the universal disk image](https://github.com/faisalmahdy/room-left/releases/download/macos-v0.9.15/RoomLeft_0.9.15_universal.dmg)
   and drag **Room Left** into **Applications**. Replace your previous copy in
   the same folder to keep your login item working. The app is ad hoc signed and
   has no Apple notarization. macOS may block a downloaded copy. You can also
   [build the app locally](#build-on-macos).
2. In Terminal, install the official command-line tools for the providers
   you use. Sign in with `claude auth login`, `codex login`, `grok login` or
   `agy`. Room Left checks common install locations, including Homebrew,
   `~/.local/bin` and nvm, even when opened from Finder.
3. Open **Room Left** in Applications. Look for the meter in the menu bar.
   The app runs without a Dock icon. Click the meter to view quotas, then
   click a provider and pin a limit to see its percentage in the menu bar.
4. Right-click the meter to check now, show the desktop widget, manage credits,
   open Settings or quit. Enable **Open at login** to start quietly. To use
   notification alerts, allow Room Left in **System Settings → Notifications**.

With the dashboard open, **⌘,** opens Settings, **⌘R** refreshes the current
view and **⌘W** hides the window. On wake, Room Left checks which providers
are due. Manual mode and paused providers stay paused. On a fresh install, subscription
and device checks are manual. Choose each schedule in **Settings → Refresh**.
Upgrades keep the subscription interval you saved.

<p align="center">
  <img src="docs/mac-quota-card.png" width="416" alt="Mac quota card with sample credit balances, quotas and dates for six subscriptions"><br>
  <img src="docs/mac-strip.png" width="416" alt="Mac slim strip with four sample quota readings">
</p>

### Import Claude readings on macOS

Open **Credits & resets** and choose the source for the default Claude account.

- For API credits, click **Billing**. Copy the **Credit balance** row and,
  if present, **Promotional credits** with their USD amounts. Paste into
  **Paste credit balances** with **⌘V**.
- For reset credits, click **Open Usage**. Copy the **Limit resets** heading
  and its rows, including any expiry dates. Paste into **Paste limit resets**.

Include the English labels. Room Left saves the parsed amounts, counts,
expiries and time locally. It only receives text pasted into those fields.
Repeat after spending credits or using a reset. Regular quota checks remain
automatic unless you select Manual. Comet auto-sync is available on Windows.

## Get started on Windows

1. Use Windows 10 or 11 x64 with the WebView2 runtime. Install and sign in to
   the official command-line tool for each app you want to track.
2. Quit any portable copy from its tray menu, then run the installer from the
   [latest release](https://github.com/faisalmahdy/room-left/releases/latest)
   or [build locally](#build-on-windows). The installer is unsigned, so Windows
   may show an unknown publisher warning.
3. Look for the mint wave icon in Start. Click the tray icon to bring Room
   Left back. The tray still shows live availability or a pinned quota. Under
   **Settings**, choose your apps, theme, check interval and whether to start
   with Windows. Right-click the tray icon to quit.

## Higgsfield subscription credits

Room Left for macOS and Windows shows your remaining Higgsfield
plan credits on the overview and under **Credits & resets → Balances**.

1. Install the [official Higgsfield CLI](https://github.com/higgsfield-ai/cli)
   using `npm install -g @higgsfield/cli` or its standalone installer.
2. Open **Settings → Apps to track → Higgsfield → Connect**. If prompted,
   choose **Sign in** and approve the CLI in your browser.
3. Use the refresh button beside the balance or **Refresh all**. This follows
   your desktop refresh schedule, including **Manual**.

Room Left uses `higgsfield workspace list --json --no-color`. It reads the
selected workspace or your only workspace. If you have several and none is
selected, choose one with the CLI. Room Left never changes your selection or
adds balances together. It saves only the credit count, plan and check time.
**Disconnect** clears that reading and any date you entered for Higgsfield.
It leaves your CLI sign-in intact. Credits have no quota window and do not
affect the ready count.

On Android, [connect Higgsfield on the Linux server](android/README.md#higgsfield-credits)
to see your balance even when your Windows laptop is off. Android 0.3.3
also shows credits in the AI widget. Use [Subscription dates](android/README.md#subscription-dates)
to set a renewal or end date on this phone for each plan. A date set on
the phone takes priority over an optional default from the 0.3.3 server.

## Subscription dates

On macOS and Windows, Higgsfield appears alongside your other AI
subscriptions. Its tile shows credits left in **cr**. Hover for the detailed
balance. A small clock marks a saved reading.

1. Open **AI → Dates** on the quota card or **Settings → Subscription dates**.
2. Select an account, then choose **Renews monthly** or **Fixed end date**.
3. Select the date on your bill and choose **Save date**. Each account has
   its own calendar, even if you have two subscriptions with the same provider.

The circular arrows mark a monthly renewal. **Ends** marks a fixed end date.
Open **Dates** to see upcoming dates in order and the number of days left.
For renewals on the 29th, 30th or 31st, a shorter month uses its last day.
The original billing day returns when the month is long enough.

<p align="center">
  <img src="docs/subscription-widget.png" width="416" alt="Sample AI widget with five quota meters, a Higgsfield credit balance and a date for each subscription">
  <img src="docs/subscription-dates.png" width="365" alt="Sample monthly renewals and fixed end dates in chronological order">
</p>

These dates are local reminders you enter yourself. They stay separate from
quota resets and credit expiries. Editing a date never changes billing or
refreshes a provider. Choose **Clear date** to remove it. If you switch to
another account or workspace in the same CLI profile, update its date too.

## Multiple subscriptions

On macOS and Windows, Room Left can track **four additional accounts** across Claude, Codex,
Grok Build and Antigravity. For example, use one extra account per provider,
or keep two work accounts and a personal account under Claude alone.
Existing Codex sign-ins, names, pins and readings carry forward.

1. Open **Settings → Accounts** and select a provider. You can name the
   default account **Personal** without changing your CLI login.
2. Select **Add account**, enter a nickname such as **Work**, then select
   **Add & sign in**. Choose the other account in the provider’s browser
   window. Nicknames can repeat across providers.
3. Open the widget again and click **Refresh** beside that account.
   Manual refresh stays manual. Limits, balances, history and pins are
   tracked separately for each account.

Each additional login uses a dedicated local CLI profile. Antigravity
requires `agy` 1.5.16 or later with isolated file storage. If the app cannot
confirm an empty profile, it stops before starting that login.
Claude Console balances and imported resets belong to the default
Claude account only. CLI checks use the account shown on the card.

Renaming only changes the label. To switch to a different subscription,
add a new entry. Removing an extra account deletes its Room Left profile
and pins. Earlier readings can remain in the rotating history log until
it expires. Sign-ins stay on the computer where you created them.
For Android, [add the account on the Linux host](android/README.md#multiple-subscriptions).

### Upgrading from Sisa 0.3.0 on Windows

Room Left is the new name for Sisa. Windows lists them separately, but they
share the same local settings and history.

1. In Sisa, turn off **Start with Windows** if enabled, then quit from the tray.
2. If you installed Sisa, uninstall it and **leave the option to delete app
   data unchecked**. Portable users can skip this step.
3. Install Room Left. Turn **Start with Windows** back on if desired.

The [original 0.3.0 release](https://github.com/faisalmahdy/room-left/releases/tag/v0.3.0)
is still available.

## Desktop widget

Open **Settings → Appearance** to follow the system appearance
or choose **Light** or **Dark**. Turn off **Glass background** for a solid
surface. The same finish applies to the dashboard, floating widget and button.

Below the mode switch, pick one of fifteen **palettes**. Each chip previews
its own colors and typeface. Tide is the original. Cockpit, Ledger, Phosphor,
Sumi, Aurora and Blueprint are Room Left’s own. T3 Code, T3 Chat, Grove,
Ocean, Ember and Iris match the built-in themes of T3 Code, and Motel and
Butter complete the set. Turn on **Separate palette for light mode** to keep a
different one for each appearance. The choice then applies to the appearance
on screen.

<p align="center"><img src="docs/palettes.png" width="832" alt="The overview in the Cockpit, Ledger, Sumi and Ember palettes with sample readings"></p>

Low, nearly out and out keep the same colors and shapes in every palette. A
palette whose accent sits close to amber or red, such as Ember, draws healthy
meters in ink so that its own color never reads as a warning.

On Windows the default widget is **Everything**: one small table, always open, with
nothing to click. It shows what is left on each subscription, and the CPU, memory
and fullest drive of this PC and your other computers. Memory and disk read as
used / total, and a bar under each figure fills up as the computer does. This PC updates every few seconds and the others are read from your
server every 30 seconds. It never uploads capacity, and subscriptions keep your
refresh setting. CPU for another computer needs
[Room Left 0.9.12 on it and server 0.3.4](docs/devices.md#cpu-from-other-computers).

Drag the widget by any part. Point at a row for every drive. Its header shows the
time and date of the last refresh and dims a number whose own check failed. It
also refreshes, zooms between two sizes, hides the widget to the tray and closes
Room Left. Click the tray icon to bring a hidden widget back.

<p align="center">
  <img src="docs/widget-everything-low.png" width="348" alt="The small widget with high CPU use, low memory and a low disk marked in amber">
  <img src="docs/widget-everything-large.png" width="436" alt="The same sample readings at the larger size, including an offline computer">
</p>

**Glance** is the home page on Windows and macOS, and an optional widget on Windows. It answers what to
use now and where to run it.

The home page is laid out like the [Android app](android/README.md). One sentence
says what to use first or what needs you, beside how many subscriptions are ready now.
Below it, every subscription is a row with what is **left** and when it **resets**,
and every device is a row with its **CPU**, free **RAM** and free **disk**.
**Today** puts the next 24 hours on one line, with the first hours given the most
room, and names the next things to refill or come back. **Next 7 days** marks each
day a longer allowance refills or a plan renews or ends. Click a day to read it.
Click a row to open that account or device. The bar along the bottom opens
**Limits**, **Devices**, **Dates** and **Settings**.

As a widget, every subscription and device is a column of water in a fixed place,
and its logo floats at the level that is left. High means go. On the floor means
stop. Point at a column for its details. Click it to zoom in on that account's limits or
that device's drives, where a dashed line marks an even pace. **Esc** goes back.
A crisp waterline is a reading from the last 15 minutes. A misty one is older. Its
number and warning stay, except for low memory, which changes by the minute.
The thin gauge beside a device is its disk.

One subscription is marked as the one to **use first**: its weekly or monthly
allowance has at least 25 points more left than the time to its reset, so that room
would go to waste. The device with clearly the most free memory stands out too. Red and
amber mark an AI allowance below **10%**, or memory or disk below **20% available**.
On the home page, a faded figure is a reading older than 15 minutes.

Press **F5** or click Refresh to check everything without uploading capacity or
scanning running apps. Opening Glance never starts a check. While the home page is
open, this computer's CPU figure is read from a local counter every few seconds.
As a widget, it minimizes to a small button that keeps every column as a bar, beside
the logo to use first or the one figure that needs a look.
Choose **Limits** to open **All limits**, a card per app with every quota, or make
that your home page under **Settings → Opens to**.

Choose another widget under **Settings → Floating widget**. Windows also supports
`roomleft.exe --overview-widget` for a direct shortcut. Under **AI**, use
the layout button to switch between the **Quota card** and **Slim strip**.

On macOS and Windows, choose **AI** for subscriptions or **Devices** for capacity.
The monitor icon on the strip or minimized button opens **Devices**.
Use the arrows to page through devices, select a row for details or
expand the widget for the full
[Devices dashboard](docs/devices.md#reading-the-dashboard).

<p align="center">
  <img src="docs/dial-light.png" width="416" alt="Light quota card with sample readings and a reset countdown">
  <img src="docs/dial-dark.png" width="416" alt="The same quota card in dark mode">
</p>

Click **−** on any page to minimize Room Left to a floating button. With **Everything**
as the widget, it returns there instead.
It shows how many apps are ready. Pin a quota to see its remaining percentage
instead. A dash means the pinned reading is unavailable.

The widget shows the logos of the apps you track. The logos are bundled
with Room Left and work offline.

<p align="center">
  <img src="docs/widget.png" width="172" alt="Claude, Codex, Grok and Antigravity logos above 3 of 4 apps ready and a ticket showing 2 reset credits">
  <img src="docs/widget-pin.png" width="172" alt="The same button showing 43% left for a pinned Claude quota">
</p>

- Click the reading to reopen the page you were using. Switch to another app
  to collapse it again. The regular dashboard still closes when you click away.
- Drag the dotted handle to move the button, card or strip. Room Left remembers
  its position and keeps expanded pages inside the monitor's work area.
- Click **×** to hide any widget except **Everything**. To bring it back, right-click the Room Left
  menu bar or tray icon and choose **Show desktop widget**.

## Credits & resets

The overview puts **Claude API credits**,
**Codex usage credits** and **Grok prepaid funds** in the same spot on each
app’s card. Hover for the exact reading or open **Credits & resets** for
details. The overview rounds down to two decimal places. A clock beside
Claude’s balance marks a saved reading.

- Claude shows the [synced Console balance](#sync-claude-api-credits) in USD.
  The total already includes promotional credits. The floating widget has
  its own display setting, which defaults to **Off** for Claude API credits.
- Codex reports credits for the signed-in account. The [OpenAI API organization
  has separate billing](https://help.openai.com/en/articles/9039756-managing-billing-for-chatgpt-and-the-api-platform).
- Grok reports [purchased funds in US cents](https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-shell/src/extensions/billing.rs).
  Room Left displays them in US dollars.
- Antigravity reports quotas. Room Left keeps quota percentages, money and
  reset credits separate.

**Credits & resets** opens with the **next 24 hours** on one line: each limit
that refills, each app that gets its access back and each reset credit that
lapses. The first hours take the most room, because that is where the
decisions are. Hover a marker for its time, or click it to open that app.

<p align="center"><img src="docs/day.png" width="416" alt="Next 24 hours with markers for Codex returning, a Claude refill, a lapsing reset credit and an Antigravity refill"></p>

Money spent beyond a plan has its own shelf in an app’s details, **Beyond the
plan**. It is never added to a balance or to a percentage.

- Grok reports what was spent on additional usage, the cap if one is set,
  when the count restarts and whether top-ups use a saved payment method.
  Its state is passed on in Grok’s own word.
- Codex reports a spend limit when a workspace sets one for you, and says
  when a workspace is out of credits or has reached its usage limit. Room
  Left then gives that as the reason, in place of a limit that did not run out.
- Claude Code says what your usage runs on, which is normally your subscription.

A card on the overview gets a line for this only while money is being spent
or a cap stops you.

<p align="center"><img src="docs/spend.png" width="416" alt="Grok details with a prepaid balance above additional usage of $3.20 spent, a restart date and a saved payment method"></p>

Hover over the widget for Codex and Grok balances. To keep one visible, open the app's details
and pin the balance. Your pinned percentage stays the same. Unpin to restore
the previous widget reading, or pick a new quota to show on both surfaces.
Missing or stale balances disappear, and an unavailable pin shows a dash.

<p align="center"><img src="docs/widget-balance.png" width="172" alt="Codex widget with a sample usage balance of 12,345.67 credits and two reset tickets"></p>

### Sync Claude API credits

Open **Claude → API credits** or **Credits & resets → Claude API credits**.
Before your first sync, the controls are already visible. The
[Claude Console panel](docs/detail.png) shows
the **Credit balance** in USD as reported by Billing, with the promotional
portion underneath. Room Left never adds promotional credits to the balance.
**Not shown** means that amount was unavailable. A confirmed zero appears
as **$0.00**.

After the first sync, choose **Credit balance** or **Promotional credits**
under **Floating widget**. The amount sits beside the current widget reading
and leaves quota pins in place. Click it to open the breakdown.
Hover for exact amounts and the last sync time. A small clock marks a saved
reading when auto-sync is off, needs attention or last succeeded at least
30 minutes ago. A dash means the chosen figure was missing. Choose **Off**
to hide it and restore the narrower widget.

<p align="center"><img src="docs/widget-claude.png" width="260" alt="Floating widget showing readiness, two reset credits and a sample Claude API balance"></p>

On macOS, [paste the readings from Billing](#import-claude-readings-on-macos).
The following sync options are for Windows.

**Automatic sync with Comet** requires the Windows desktop version of Comet
and Node.js in their standard install locations.

1. Click **Connect Comet**. Room Left opens a separate Comet window.
2. Sign in to Claude Console there. Select the organization linked to your plan
   and check that its balances appear on Billing.
3. Close that window. In **Manual** mode, click **Sync** to check the balance.
   With scheduled refreshes, Room Left checks immediately and then every 15 minutes
   while running, even when the widget is minimized and your usual browser is
   closed. **Sync** runs an extra check. **Reconnect** lets you switch
   organizations or sign back in if the session expires.

Comet keeps this sign-in in its own profile under
`%LOCALAPPDATA%\io.github.faisalmahdy.sisa\ClaudeComet`. Background checks
use a short-lived headless Comet process and a private pipe to read the rendered
Billing totals. Room Left never copies your usual browser profile or extracts
session cookies. No browser extension or API key is required. **Stop auto-sync**
keeps your last reading. **Clear & stop** also removes the saved balance.
To sign out of the separate profile, open **Reconnect**, sign out of Claude
Console in that window, close it, and stop auto-sync.

**One-time sync** also works with automatic checks off. Open
[Billing](https://platform.claude.com/spending/billing) in Comet, Edge or Chrome.
Keep the totals visible in one browser window and click **Sync**. Room Left
reads the visible text using Windows UI Automation.

Both readers expect English balance labels. Failed checks preserve the last
successful amounts and timestamp. Each successful sync replaces that snapshot
with the visible totals for the selected organization. Check
[Billing](https://platform.claude.com/spending/billing) for [promotional credit
expiry dates](https://platform.claude.com/docs/en/about-claude/api-credits-for-subscribers)
and [API usage](https://platform.claude.com/spending/api-usage) for requests and tokens.

### Reset credits

A ticket on the widget shows your unused reset credits. Hover for the
next expiry. On the overview, a credit that expires within 24 hours says how
many lapse and when. If you pin a quota or balance, the ticket follows that app.
Open **Credits & resets** or **Codex** to see each expiry in local time, soonest first.
Credits expiring together share a row.

**Claude** lists saved [limit resets](https://support.claude.com/en/articles/17007452-what-is-a-limit-reset)
in subscription settings. On macOS, [paste the Usage rows](#import-claude-readings-on-macos).
On Windows, open **Claude → Limit resets → Open Usage**
in Room Left. Keep the whole **Limit resets** section visible in one signed-in
browser window, then select **Sync resets** in Room Left. The Windows reader
checks visible English labels on [Claude Usage](https://claude.ai/settings/usage).
It never activates a reset. Room Left saves the count, reset types, reported
expiries and check time on this PC. **Clear** removes that reading.

The Claude reading is manual and separate from Console auto-sync. Sync again
after using a reset or switching accounts. The widget and overview count it
for up to 24 hours and remove credits at known expiry times. Older readings
stay in the details with their check time. Failed reads preserve the last
successful check. Date-only offers keep the date Claude shows.

With Comet auto-sync connected, **Open Usage** opens Room Left’s separate
Comet window. **Show Comet** brings that same window back to the front,
even after Room Left restarts. Sign in to Claude there if prompted. A Claude
Console sign-in can still leave Claude Usage signed out. Scroll to **Limit
resets**, select **Sync resets** in Room Left and close the window after the
check. Room Left reads only that Comet process for this check. Background
Billing checks resume when the window closes. With auto-sync off, **Open
Usage** uses your default browser for a one-time visible check.

**Codex** reports saved resets automatically. Room Left shows
a confirmed zero in the details and hides the balance when the reading is
stale or missing. If Codex sends a count without dates, you'll see **Expiry
not reported**. Room Left never spends a credit. Automatic quota refills
keep their own countdowns.

<p align="center">
  <img src="docs/claude-resets.png" width="375" alt="Sample Claude weekly and Fable limit resets with separate expiries and a manual sync button">
  <img src="docs/credits.png" width="375" alt="Sample Codex details showing two reset credit expiry dates, the next automatic refill and a separate usage credit balance">
</p>

## Pick a quota design

Up to two lines under the ready count say what needs you: an app that is back
at a known time, then the limit with the least room. One never hides the
other. Click either to open that app. Use the column headings to simplify the
view. Room Left remembers both choices.

- An open triangle marks a limit at 30% or less, a filled triangle 10% or
  less, and a clock a limit that has run out. An app with a tight limit
  shows the same mark beside its name instead of the ready dot.
- A limit that has run out shows ticks of time in place of an empty bar: the
  part of the window already served, then the part still to wait. The card
  names what you can do for free, which is to wait or to switch to the app
  with the most room, and offers to [hold your place](#hold-my-place). Its
  details list each way forward with what it costs.
- Two or more untouched limits in one pool, such as Antigravity’s Claude and
  GPT models, share a single line until one of them is used.
- The picture in the header follows your readings. The tide is the average
  room across your apps. Each app is a boat, aground while it is blocked. The
  lamp is lit only when a limit is reached or nearly out, and fog means some
  readings are old. Hover it for the same in words.
- The footer shows when the oldest reading on the page was taken.

- Click **All quotas** to switch to [**Lowest only**](docs/focus.png). Each
  app shows the visible live quota with the least room left. Open an app
  to see all its limits. This filter leaves alerts and pins alone.
- Click **Resets in** to switch from countdowns to **Resets at** in local time.

Open **Customize** to choose **Bars**, **Blocks**, **Rings** or **Compact**.
Each shows the same percentage **left** and time to reset. Bars and Blocks
also mark the amount you would have left at an even pace. In an app’s
details the gap is given in time, such as **1h 33m to spare** or **Rest
1d 11h to be back on pace**.

<p align="center">
  <img src="docs/blocks.png" width="30%" alt="Blocks divide each allowance into tenths">
  <img src="docs/rings.png" width="30%" alt="Rings show a gauge beside each quota">
  <img src="docs/focus.png" width="30%" alt="Lowest only shows one quota per app and local reset times">
</p>

- **[Customize](docs/customize.png)** lets you reorder apps, set a different
  style for any app and choose the quotas to show. A hidden limit still counts
  toward availability. New limits appear automatically. Reset layout restores
  the defaults without touching alerts, theme or tracking.
- **Pin** one limit in Customize or in the app's details to put its remaining
  percentage in the menu bar or tray. Hover for the name and reset. A stale
  pin shows a dash on macOS or a warning in the Windows tray. Unpin to return
  to the icon showing the share of apps ready.
- **Quota card** and **Slim strip** show each app’s visible pinned limit first.
  Without a pin, Claude shows the weekly limit for all models, or a dash if it
  is hidden or unavailable. Other apps show their lowest nonempty quota.
  A blocked app shows its reset countdown when known. Hover for details or
  click an app to open it.

<p align="center"><img src="docs/mini.png" width="416" alt="Slim strip with a Codex reset countdown and sample remaining percentages"></p>

- **Credits & resets** groups automatic refills by whether they restore
  access. If two account limits are empty, the later reset is the one that
  matters. Hitting a single
  model or pool limit can leave other models available.
- **App details** show all reported limits, plan extras such as Codex credits,
  spare resets and Claude activity when available. The chart covers the
  current window only. The dashed line is a steady pace, not a prediction.
  The shaded wedge is [where the limit is heading](#where-a-limit-is-heading).
- **Quota alerts** tell you when an app runs out, with the time it is back,
  and again when a fresh reading confirms it has returned. These two are on
  for the installed app unless you choose **Off**. Select 10%, 20% or 30% left
  to add a warning on the way down, and another at 10%, the same level the
  filled triangle marks. The first reading is silent. A note you left with
  **Hold my place** leads the alert that says the app is back.
- **⌘R** on Mac or **F5** or **Ctrl+R** on Windows refreshes the current view.
  **Esc** goes back or hides Room Left. A provider paused after token use needs
  an individual retry.

### Hold my place

When a limit stops you, open that app and write one line under **Hold my
place** about what you were doing. Room Left keeps it and hands it back when
a fresh reading shows the app usable again. The alert that says the app is
back leads with **You were here**, and the line returns to the app’s card on
the overview. Open the app and select **Copy** to take the note with you or
**Done** to dismiss it.

<p align="center">
  <img src="docs/place.png" width="375" alt="Codex details listing three ways forward above a held note that reads step 3 of the migration">
  <img src="docs/place-back.png" width="375" alt="The overview after Codex returned, with the note back on its card and a line saying it is waiting">
</p>

Only a new reading returns a note. A countdown reaching zero never does. If
the app stops again before you dismiss the note, it is held again. A returned
note leaves by itself after 24 hours. Notes stay on this computer with your
preferences.

### Where a limit is heading

Once a window has some history, an app’s **History** chart adds a shaded
wedge and one sentence. They span two paces you have actually kept: the
average of the window so far, and the latest stretch, which is an hour of a
5-hour session or a day of a week. For example, **At your pace it runs out
between Fri 15:00 and Sat 07:00, before the reset** or **On course to reset
with 20% to 44% unused**. A limit that could run out early also says so in
its own row.

<p align="center"><img src="docs/forecast.png" width="416" alt="A history chart with a shaded wedge from the latest reading to the two times the limit would run out"></p>

It is a range and never a promise. Room Left gives no forecast in the first
twentieth of a window, without enough recorded history, or from a reading
that is old.

## Status line

Use `--devices` to open the Devices dashboard. `--capacity` prints memory and disk
JSON and exits. Add `--all` to include your Tailscale list and fetch readings
from the selected server. These queries do not include CPU or app activity, upload readings or check quotas.

Use `--status` to print the last saved readings for a shell prompt or status
bar. This exits without opening the dashboard or checking providers. Run
`roomleft.exe --status` on Windows. On macOS, use the installed app's binary.

```sh
"/Applications/Room Left.app/Contents/MacOS/roomleft" --status
```

```text
Claude 43% | Codex back 19:58 | Grok 9%! | Antigravity 61%
```

Each app shows the figure that decides whether you can use it: its tightest
account-wide limit, or its best pool when it has none. **back** gives the
time a blocked app returns and **!** marks 10% or less. **?** means the saved
reading is too old to vouch for, which is what every app shows while Room
Left is not running. The command reads two local files. It never starts a
check, opens a window or wakes the running app, and the line is plain ASCII.

The installer puts the program in `%LOCALAPPDATA%\Room Left`. PowerShell only
waits for a windowed program inside a pipeline, so keep the `Out-String`:

```powershell
$room = & "$env:LOCALAPPDATA\Room Left\roomleft.exe" --status | Out-String
```

## Readings and privacy

| App | Source |
|---|---|
| Claude | Claude Code's `claude -p "/usage"` report for quotas. Optional [Claude imports on macOS](#import-claude-readings-on-macos) or Windows sync for [saved resets](#reset-credits) and [Console balances](#sync-claude-api-credits). |
| Codex / ChatGPT | `codex app-server` using `account/rateLimits/read` |
| Grok | `grok agent stdio` using `_x.ai/billing` or the legacy `x.ai/billing` method. If unavailable, Room Left reads the Grok CLI's saved sign-in to contact its billing endpoint directly with redirects disabled. |
| Antigravity | `agy -p "/usage" --output-format json`. This CLI may start configured MCP servers during a check. |

Room Left checks the accounts currently signed in through those tools. It has no
analytics service, cloud sync or browser cookie access. Provider status checks
are designed to avoid prompts. If Claude Code or Antigravity reports a model
turn or token use, Room Left rejects that result and pauses automatic checks for
that provider. Check your CLI version before retrying.

The readings, preferences, held notes and history are stored under
`~/Library/Application Support/io.github.faisalmahdy.sisa` on macOS and
`%APPDATA%\io.github.faisalmahdy.sisa` on Windows. These files can include private usage
and local activity. Keep them out of public bug reports. Room Left loads recent
history once, rotates the log at 8 MiB with one previous segment, and sends
at most 1,024 points per chart to the interface.

On the desktop, **Settings → Refresh** controls AI subscriptions and Devices
separately. Both default to manual on new installs. Upgrading keeps any existing
subscription interval. Manual mode pauses background quota checks, including
startup, retries, checks after a reset and Windows Claude Billing sync.
Capacity sharing has its own switch under **Devices → Tailscale and sharing**.
Use **Refresh all** on the dashboard or **Check now** in the menu bar or tray.
On an app's details page, **⌘R** on Mac or **F5** on Windows checks just that app.
Countdown timers keep using saved readings.

With a schedule, each provider checks independently at the selected interval
and shortly after a known reset or credit expiry.
Failures or readings older than 15 minutes dim the old
figures. Passed resets hide the old percentage until there is a new reading.
Unavailable apps do not count as ready. Apps with no installed CLI and no
prior reading are listed separately.

## Build locally

### Build on macOS

Install the Xcode Command Line Tools and stable Rust with rustup. From the
repository root, choose a native build or a universal disk image.

```sh
cargo test --workspace --locked
./scripts/build-macos.sh          # native app
./scripts/build-macos.sh bundle   # native app and disk image

rustup target add aarch64-apple-darwin x86_64-apple-darwin
./scripts/build-macos.sh universal
```

The app is in `target/release/bundle/macos/Room Left.app`. The disk image
and SHA-256 checksum are in `target/release/bundle/dmg/`. Use `--quiet` to
start in the menu bar or `--widget` to open the desktop widget.

To test the interface with sample data, install Node.js and run the WebKit suite.

```sh
npm install --no-save --no-package-lock --ignore-scripts playwright-core@1.66.0
node node_modules/playwright-core/cli.js install webkit
WEBKIT=1 node scripts/test-ui.cjs
```

### Build on Windows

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
$env:CHROME_PATH = "$env:LOCALAPPDATA\Perplexity\Comet\Application\comet.exe"
node scripts/test-ui.cjs
node scripts/test-comet.cjs
# Optional Windows accessibility test with synthetic Billing pages in temporary browser windows
node scripts/test-console.cjs
```

The Tide icon and installer graphics are checked in. To regenerate them after
editing [the SVG](app/ui/logos/tide.svg), use the same Chromium setup on
Windows and run `node scripts/make-icons.cjs`. It writes the PNGs, a ten-size
Windows icon and the two NSIS bitmaps to `app/src-tauri/icons`.

The Rust workspace contains the provider readers and display rules in
`crates/core` and the desktop host, scheduler, history and menus in
`app/src-tauri`. The interface is in `app/ui`. The tests do not poll providers.

## Credits and licence

Room Left is an independent project inspired by
[Headroom](https://github.com/kylezantos/headroom) by Kyle Zantos and its
[interactive usage demo](https://headroom.day/). It has its own name and icon.
The screenshots here use synthetic data.

Licensed under the [GNU General Public License v3.0](LICENSE).
See [NOTICE.md](NOTICE.md) for attribution. Room Left is not affiliated with
Headroom or the AI providers. Product names are trademarks of their owners.
