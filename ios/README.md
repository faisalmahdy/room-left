# Room Left for iPhone and iPad

Room Left shows which AI subscription to use first, how much each one has left
and when it resets, next to the storage, RAM and CPU of your devices. It is
the same one-glance layout as the [Android app](../android/README.md), built
with SwiftUI for iOS and iPadOS 16 or later.

- **Glance** says what to use first or what needs attention. Below it is one
  row for each Claude, Codex, Grok Build and Antigravity account, your
  Higgsfield credits and each device. **Today** places the next 24 hours of
  resets on one line and **Next 7 days** marks refills and renewals. Tap an
  account to open its limits in place. Pull down or tap the arrow to sync.
- **Limits** lists every limit of every account. **History** charts a limit
  through its current window and forecasts where it is heading.
- **Devices** shows this iPhone or iPad in full, then every other device the
  server knows. **Share RAM** is there too.
- **Dates** holds each plan's next renewal or end date. Tap a plan to set one.
- **Settings** has the server, auto-refresh and the Claude weekly limit.

Subscriptions and other devices come from the Room Left
[Linux service](../android/server/) over Tailscale. It keeps checking while
your computers are off. This device's own storage and RAM need no server, and
**Explore sample readings** shows the whole app before you connect one.
**Only RAM can be shared from iPhone and iPad.**

The app uses Apple frameworks and the Rust quota readers it shares with the
Android and desktop apps. It has no widgets, notifications or background
refresh yet.

To view other computers without installing anything, use **Copy dashboard
link** in the desktop app and open the [private dashboard](../docs/devices.md#view-from-a-browser)
in Safari with Tailscale connected. The browser cannot supply local readings.

## Install from Xcode

1. On a Mac with Xcode 16 or later, install Rust with [rustup](https://rustup.rs)
   and add the iPhone targets. Xcode builds the readers itself on each run.

   ```sh
   rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
   ```

2. Open [RoomLeft.xcodeproj](RoomLeft.xcodeproj). Use an Xcode version that
   supports the OS installed on your devices.
3. Add your Apple Account in Xcode Settings. In the **RoomLeft** target under
   **Signing & Capabilities**, keep automatic signing on, select your team,
   and replace `org.example.RoomLeftCapacity` with a unique bundle identifier.
   A free Personal Team works for local testing. Its signing profiles usually
   expire after seven days, so run the app from Xcode again to renew.
4. Connect and trust the iPhone, enable **Developer Mode** under **Settings →
   Privacy & Security** if prompted, and select it as the run destination.
   Choose **Product → Run**. Repeat for the iPad. Simulator runs omit the
   Mac's local readings and disable uploads.

If the build stops at **Build the shared readers**, Xcode could not find Rust
or one of the targets above. The message names what is missing.

### Without Xcode

Each run of this repository's [CI workflow](../.github/workflows/ci.yml)
uploads `room-left-ios-unsigned`, which holds `RoomLeft-unsigned.ipa`. It is
**not signed**, so an iPhone will not install it as it is. A signing tool on
your computer can sign it with your own Apple Account and install it. The
seven-day limit of a free account applies there too.

## Connect and share

1. Use your own untagged devices on the same Tailscale account. Enable MagicDNS
   and HTTPS and run the [Linux service](../android/server/) behind private
   Tailscale Serve on port 8443. Sign in to each AI tool on that machine.
   Older quota-only servers need an upgrade to list devices. Keep the service
   private and avoid Funnel.
2. Connect Tailscale on each device. In Room Left, tap **Connect server**, enter
   the server's full MagicDNS name such as `machine.tailnet.ts.net`, and tap
   **Connect**. Only the optional suffix `:8443` is accepted. Allow local
   network access if iOS asks. No token, password or Tailscale key is needed.
   Connecting syncs once.
3. **Sync now** asks the server to check your subscriptions and waits up to
   a minute for the answer. **Auto-refresh subscriptions** in Settings does
   the same when Room Left opens and every 5 minutes while it is open. It
   starts off, because a check runs the signed-in tools on your server.
   Device readings update every 12 seconds while the app is open.
4. Viewing is the default. On each real iPhone or iPad, turn on **Share RAM**
   in **Devices** and confirm the named server to report total and estimated
   available RAM. Your other devices can view this report. The server keeps
   the last report in memory for up to 24 hours, so a dated reading may remain
   after sharing stops.

**Sharing is foreground-only.** The app polls every 12 seconds while active.
Locking the screen or switching away cancels the loop. Returning resumes RAM
sharing if consent is still active. Turning **Share RAM** off, changing or
disconnecting the server, or relaunching the app clears consent. Open
**Settings** and tap the server to change or disconnect it.

**Storage stays on the device in every build.** Apple's [disk-space reason
85F4.1](https://developer.apple.com/documentation/bundleresources/app-privacy-configuration/nsprivacyaccessedapitypes/nsprivacyaccessedapitypereasons)
permits on-device display and limits off-device display to specific local
network conditions. Tailscale may cross the Internet, and the server can
forward a retained report to a viewer elsewhere. For this reason, check each
iPhone or iPad’s storage on that device, even when sharing RAM is enabled.

## What stays on the device

- The server address, the two switches in Settings and the dates you set.
- The last reading of each account as the readers reduce it: the name, plan,
  limits, reset times, balances and the nickname an extra account has on the
  server. Account identifiers, tokens and raw tool output are not kept.
- The earlier percentages of each limit's current window, for **History**
  and its forecast.

Readings are saved in the app's own folder, protected until the device is
first unlocked and left out of backups. Changing or disconnecting the server
clears them. The app has no analytics, no background tasks and no account of
its own.

HTTPS requests go only to the server you entered: `GET /v1/capacity` and an
optional `PUT` for RAM, and `POST /v1/usage/refresh` followed by
`GET /v1/usage` for subscriptions. The app verifies TLS through iOS, rejects
redirects and limits a capacity download to 1 MiB and a subscription download
to 512 KiB. A RAM upload is under 16 KiB and contains version 1, RAM counters
and an always-empty `disks` array. The server derives identity and time.

## Reading the screens

- **Left** is what remains of a limit, and **Resets in** is the wait. On
  **Glance** a figure and its bar turn coral below 10%. In **Limits**, amber
  means 30% or less and coral means 10% or less. **Out** means a limit is
  reached, and its bar then shows how much of the window has passed. A grey
  row is a saved reading that could not be refreshed or is over 15 minutes old.
- With **Claude weekly limit** on, each Claude row shows the weekly limit for
  all models. Turn it off to show each account's lowest limit.
- In **Devices** the bars show how much is left. On live readings, amber
  indicates low RAM (10% or less) or low disk space (15% or less). Coral marks
  5% or less for either. Swap is shown separately and never triggers a
  warning. Storage uses Foundation's data-volume capacity and available
  bytes. Settings may count reclaimable space differently. When space is low,
  open **Settings → General → iPhone Storage** or **iPad Storage** to see what
  is using space.
- A remote disk can have more free bytes than the reporting account can use.
  Used space is total minus free. Reserved space is free minus available.
  Without a separate free count, the meter labels the combined amount
  **used or reserved**. Removable disks are marked individually.
- Total RAM comes from `ProcessInfo.physicalMemory`. Estimated available RAM
  adds free and inactive pages from public Mach host statistics. Some pages
  may still be needed. This is a device-wide estimate. If unavailable, only
  the total is shown and uploads pause until the estimate returns. Missing
  storage readings never block a RAM report.
- Offline or stale device readings are grey. A sample must be at most 45
  seconds old by the server's clock and the device must be online to count as
  live. Each peer needs its own reporter.

## Check a build

From this directory on a Mac with Rust, run the readers' tests and the app's
model tests, then compile both configurations without signing or connecting
a device. The model tests use made-up reports and need no account.

```sh
rustup target add aarch64-apple-ios
./Tests/run.sh
work=$(mktemp -d)
for configuration in Debug Release
do
  xcodebuild -project RoomLeft.xcodeproj -target RoomLeft \
    -configuration "$configuration" -sdk iphoneos \
    SYMROOT="$work/products" OBJROOT="$work/objects" CODE_SIGNING_ALLOWED=NO build
done
```

On real devices, connect a server and check that **Glance** names an account
and lists every signed-in tool, that **Sync now** updates the time beside the
server name, and that a date set in **Dates** appears under **Next 7 days**.
Verify that connecting alone leaves sharing off. Enable **Share RAM** and
check that a second device sees RAM without disk details or a duplicate entry
for itself. Lock the reporting device for a minute and check the reading
becomes stale or offline. Switch servers and confirm that sharing is off and
the earlier readings are gone. With Tailscale disconnected, local meters
should continue to update and saved subscription readings should turn grey.
