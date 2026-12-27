# Room Left for iPhone and iPad

This SwiftUI companion shows the iPhone or iPad’s own storage and RAM without
a server. Connect to the Room Left Linux service to view RAM and volumes from
your other Tailscale devices. **Only RAM can be shared from iPhone and iPad.**
The app uses only Apple frameworks and supports iOS and iPadOS 16 or later.

To view other computers without installing anything, use **Copy dashboard
link** in the desktop app and open the [private dashboard](../docs/devices.md#view-from-a-browser)
in Safari with Tailscale connected. The browser cannot supply local readings.

## Install from Xcode

1. On a Mac with Xcode 16 or later, open [RoomLeft.xcodeproj](RoomLeft.xcodeproj).
   Use an Xcode version that supports the OS installed on your devices.
2. Add your Apple Account in Xcode Settings. In the **RoomLeft** target under
   **Signing & Capabilities**, keep automatic signing on, select your team,
   and replace `org.example.RoomLeftCapacity` with a unique bundle identifier.
   A free Personal Team works for local testing. Its signing profiles usually
   expire after seven days, so run the app from Xcode again to renew.
3. Connect and trust the iPhone, enable **Developer Mode** under **Settings →
   Privacy & Security** if prompted, and select it as the run destination.
   Choose **Product → Run**. Repeat for the iPad. Simulator runs omit the
   Mac's local readings and disable uploads.

## Connect and share

1. Use your own untagged devices on the same Tailscale account. Enable MagicDNS
   and HTTPS and run the capacity-enabled [Linux service](../android/server/)
   behind private Tailscale Serve on port 8443. Older quota-only servers need
   an upgrade. Keep the service private and avoid Funnel.
2. Connect Tailscale on each device. In Room Left, tap **Connect server**, enter
   the server's full MagicDNS name such as `machine.tailnet.ts.net`, and tap
   **Connect**. Only the optional suffix `:8443` is accepted. Allow local
   network access if iOS asks. No token, password or Tailscale key is needed.
3. Viewing is the default. On each real iPhone or iPad, turn on **Share RAM**
   and confirm the named server to report total and estimated available RAM.
   Your other devices can view this report. The server keeps the last report
   in memory for up to 24 hours, so a dated reading may remain after sharing
   stops.

**Sharing is foreground-only.** The app polls every 12 seconds while active.
Locking the screen or switching away cancels the loop. Returning resumes RAM
sharing if consent is still active. Turning **Share RAM** off, changing or
disconnecting the server, or relaunching the app clears consent. Tap the
server name to edit or disconnect. Only the server address is saved.

**Storage stays on the device in every build.** Apple's [disk-space reason
85F4.1](https://developer.apple.com/documentation/bundleresources/app-privacy-configuration/nsprivacyaccessedapitypes/nsprivacyaccessedapitypereasons)
permits on-device display and limits off-device display to specific local
network conditions. Tailscale may cross the Internet, and the server can
forward a retained report to a viewer elsewhere. For this reason, check each
iPhone or iPad’s storage on that device, even when sharing RAM is enabled.

## Reading the meters

- The bars show how much is left. On live readings, amber indicates low RAM
  (10% or less) or low disk space (15% or less). Coral marks 5% or less for
  either. Swap is shown separately and never triggers a warning. Storage uses
  Foundation's data-volume capacity and available bytes. Settings may count
  reclaimable space differently. When space is low, open **Settings → General
  → iPhone Storage** or **iPad Storage** to see what is using space.
- A remote disk can have more free bytes than the reporting account can use.
  Used space is total minus free. Reserved space is free minus available.
  Without a separate free count, the meter labels the combined amount
  **used or reserved**. Removable disks are marked individually.
- Total RAM comes from `ProcessInfo.physicalMemory`. Estimated available RAM
  adds free and inactive pages from public Mach host statistics. Some pages
  may still be needed. This is a device-wide estimate. If unavailable, only
  the total is shown and uploads pause until the estimate returns. Missing
  storage readings never block a RAM report.
- Offline or stale readings are grey. A sample must be at most 45 seconds
  old by the server's clock and the device must be online to count as live.
  Each peer needs its own reporter.
- HTTPS requests go only to `/v1/capacity`. The app verifies TLS through iOS,
  rejects redirects and limits downloads to 1 MiB. An optional PUT under
  16 KiB contains version 1, RAM counters and an always-empty `disks` array.
  The server derives identity and time. The app has no analytics or background
  tasks.

## Check a build

From this directory on a Mac, run the standalone model tests and compile both
configurations without signing or connecting a device.

```sh
work=$(mktemp -d)
swiftc -O RoomLeft/Capacity.swift Tests/CapacityTests.swift -o "$work/CapacityTests"
"$work/CapacityTests"
swiftc -D DEBUG RoomLeft/Capacity.swift Tests/CapacityTests.swift -o "$work/DebugTests"
"$work/DebugTests"
for configuration in Debug Release
do
  xcodebuild -project RoomLeft.xcodeproj -target RoomLeft \
    -configuration "$configuration" -sdk iphoneos \
    SYMROOT="$work/products" OBJROOT="$work/objects" CODE_SIGNING_ALLOWED=NO build
done
```

On real devices, verify that connecting alone leaves sharing off. Enable
**Share RAM** and check that a second device sees RAM without disk details
or a duplicate entry for itself. Lock the reporting device for a minute and
check the reading becomes stale or offline. Switch servers and confirm sharing
is off. With Tailscale disconnected, local meters should continue to update.
