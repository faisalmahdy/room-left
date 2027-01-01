# Memory and storage across your devices

Open **Devices** to see available memory and disk space across your machines.
In [Room Left 0.9.15 for macOS](../README.md#get-started-on-macos) and
[0.9.14 for Windows](../README.md#get-started-on-windows), you can also see
CPU usage and the busiest apps on the computer in front of you. Select
**Low** to find devices running short of RAM or disk space. You can also
check capacity on your phone with the [Android 0.3.9 preview](../android/README.md).

<p align="center">
  <img src="devices.png" width="365" alt="Sample Windows dashboard with CPU, RAM, disk space, top apps and a low drive on another computer">
  <img src="device-detail.png" width="365" alt="Sample Linux details with RAM, a root filesystem, a removable drive and swap">
</p>

## Start here

1. For this computer alone, open **Devices** and choose **Check now**. It works offline and needs no AI account.
2. For several devices, [set up or upgrade one Linux server](#linux-server).
   The server measures its own capacity when a viewer requests it.
3. On Windows or Mac, open **Devices → Tailscale and sharing** using the
   network icon at the top. Choose that Linux machine. Connecting lets you
   view the data. To let your other devices see this machine, enable
   **Share this PC’s capacity** or **Share this Mac’s capacity**.
4. On Windows or Mac, [choose the machines you want to see](#choose-your-devices).
5. Use **Copy dashboard link** to view readings in a browser, **Copy server
   address** for the mobile app, or **Copy reporter command** for a Mac or
   Linux computer without the desktop app. Each machine needs
   its own collector. Tailscale supplies private connectivity and the list of
   devices, but it does not provide their RAM or disk counters.

Use the same Tailscale account on your own untagged devices. The desktop
uses the local Tailscale CLI to list your peers. Different Tailscale IDs
are distinct entries, even if their names are similar. A guest, a second
OS or a re-enrolled machine can appear separately. Totals are per device.

<a id="choose-your-devices-on-windows"></a>

## Choose your devices

New installations start with **This Mac** or **This PC**. Connecting a
server and choosing its card are separate steps. Add the server itself if
you want to see its storage.

**Upgrading a Mac with a connected server?** Version 0.9.4 and later keep showing all
eligible Tailscale devices when you refresh. It leaves your sharing and
refresh settings alone and saves no new device names or IDs. You can
customize **This Mac** right away. To customize other devices, click
**Choose devices**. The first time you click **Add**, the dashboard and
widget switch to your personal list. Add each machine you want to keep
visible. Removing the last one leaves **This Mac** alone. Disconnecting
or switching servers also ends the old all-devices view.

**Upgrading Room Left on Windows?** Upgrades from versions before 0.9.0
start with **This PC** only. Upgrades from 0.9.0 or later keep your devices and nicknames.
Your server connection, sharing preference and refresh schedule stay in place.

1. Open **Devices → Add device**, or **My devices → Add from Tailscale** in
   the widget. Search by device name or operating system. You can add an
   offline device if it still appears in Tailscale.
2. Select **Add** beside each device you want. Choose **Done** and go back
   to **Devices**.
3. Refresh to read the latest reports. A device that has never sent a reading
   appears without numbers. Open its row for setup instructions.
4. Under **My devices**, use the pencil to edit a device’s name, icon and color.
   Use the trash icon and confirm **Remove** to take a remote card off the
   list. You can add it again.

<p align="center">
  <img src="devices-manage.png" width="365" alt="My devices with local names and edit controls">
  <img src="devices-add.png" width="365" alt="Search and select personal Tailscale devices">
</p>

These choices apply to the widget and dashboard on this computer. Removing a card
keeps the server connection, Tailscale membership and sharing permissions
intact. To stop sending readings, turn off capacity sharing on the reporting
device. The phone, browser view and explicit `--capacity --all` command still
use their own full lists.

### Change a device's icon, color or name

**Android 0.3.5+** · Open **Devices** and tap the pencil on a device icon.
The [Android editor](../android/README.md#customize-a-device) updates the dashboard,
widget and picker on this phone. Each device keeps its original Tailscale identity.

**macOS 0.9.4+ and Windows 0.9.2+** ·
Open **Devices → My devices**. Click the icon or pencil beside **This Mac**,
**This PC** or any saved device. You can also open the editor from a
device’s details. Before the first reading, click your computer’s icon
in the widget.

1. Choose from 14 icons and six colors. The preview updates as you choose.
2. Optionally enter a **Display name** of up to 32 characters.
3. Select **Save changes**. Your choices appear in the widget and dashboard,
   even offline. With a custom icon inside the CPU ring, the percentage moves
   below the device name.

Choose **Auto** to restore the default icon, **Theme** to follow the app’s
colors, or clear the display name to use the original. You can reset each
choice independently.

For example, if you call `workshop` **Home server**, Room Left shows **Home
server** first and keeps `workshop` underneath. Open the row to see both
names in full. Your choices stay on this computer and follow the device’s
Tailscale ID. The Tailscale name and connection stay unchanged.

**Before downgrading Room Left for Windows to 0.9.0 or 0.9.1**, choose
**Auto** and **Theme** for each customized device and save. Those versions
can show an empty device list if it contains custom icons or colors.

<p align="center">
  <img src="mac-device-editor.png" width="365" alt="Mac device editor with a custom name, a laptop icon and a blue accent">
  <img src="devices-rename.png" width="365" alt="Edit device with a violet laptop icon, a custom display name and the original Tailscale name">
</p>

## View from a browser

With Tailscale connected, open the link from **Copy dashboard link** on
another device. It looks like `https://workshop.example.ts.net:8443/devices`.
The root URL works too. Keep this address private. You can bookmark it or
add it to the home screen. No app installation, password or API key is needed.

The read-only page shows available and used RAM, each drive, swap, warning
levels and timestamps. Select **Refresh** for a snapshot, or turn on **Auto-refresh**
for checks every ten seconds while visible. Your browser remembers this choice.
Leaving the page clears the displayed readings and pauses requests. A browser
can view the latest reports but cannot collect the phone or computer's own
capacity. To add readings from that device, follow the steps below.

<p align="center">
  <img src="devices-browser.png" width="760" alt="Private browser dashboard showing two reporting computers and two devices awaiting measurements">
</p>

## Linux server

Use a trusted single-user Linux host with Python 3.10+, systemd user services,
Tailscale, MagicDNS and HTTPS. Run one of the following commands at the
repository root as the regular user, without sudo. For the bundled installer,
download [RoomLeft-Server-0.3.3.sh](https://github.com/faisalmahdy/room-left/releases/download/android-v0.3.3-preview/RoomLeft-Server-0.3.3.sh)
and replace `android/server/install.sh` with `./RoomLeft-Server-0.3.3.sh`.
The bundled 0.3.3 installer has no [CPU sharing](#cpu-from-other-computers).

**Already running the Room Left service for Android?** Upgrade as the original
user. This backs up the managed server code when it changes, preserves your
provider choices, owner, accounts and Tailscale route, and restarts the
service if it is running.

```sh
sh android/server/install.sh --upgrade
```

**New server for devices only?** This creates a private HTTPS route and a
user service without starting any AI tools. For both capacity and subscription
checks, follow the [provider installation instructions](../android/README.md#install-on-omarchy-or-another-linux-host)
instead. Using `--devices-only` on an existing service would change its provider choices.

```sh
sh android/server/install.sh --devices-only
```

Verify the installation. The version output should include `(Devices v1)`.
The server starts at user sign-in. For unattended reboots, see the
[Linux service notes](../android/README.md#install-on-omarchy-or-another-linux-host).

```sh
python3 -I ~/.local/share/room-left/server.py --version
systemctl --user is-active room-left.service
tailscale serve status
```

The private origin is the machine's full MagicDNS name on port 8443, such as
`workshop.example.ts.net:8443`. Tailscale HTTPS certificates can place that
DNS name in public certificate logs. Keep the route private. Never use Funnel
or expose the loopback listener.

## Other computers

**Windows and macOS.** In the desktop app,
choose the same server and enable capacity sharing on that computer.
In manual mode, refreshing the full Devices dashboard sends one reading
when sharing is enabled. For regular reports about
every 15 seconds, also enable **Settings → Refresh → Auto-refresh Devices**.
This includes time in the tray or menu bar. Quitting stops uploads. Disconnect or turn
off the sharing switch to stop future uploads. A server change requires a
new opt-in.

**Mac or Linux without the desktop app.** Copy [RoomLeft-Reporter.pyz](https://github.com/faisalmahdy/room-left/releases/download/android-v0.3.3-preview/RoomLeft-Reporter.pyz) to the
computer, connect Tailscale, and run this in the folder containing the file.
Use Python 3.10+ and replace `workshop` with your Linux server's short machine
name. The Mac and Windows dashboards can copy this command for you.

```sh
python3 -I RoomLeft-Reporter.pyz --once workshop
```

The reporter verifies the server, sends one reading and exits. For updates
about every 15 seconds, omit `--once` and keep the command running. Use **Ctrl+C**
to stop. A closed terminal, sleep or a dropped connection can make a reading
stale. Use only one reporter per device.

From a checkout you can run `python3 -I android/server/report.py workshop`.
To package the standalone reporter and installer, use

```sh
python3 -I android/server/bundle.py --reporter RoomLeft-Reporter.pyz
python3 -I android/server/bundle.py RoomLeft-Server-0.3.4.sh
```

### CPU from other computers

A shared reading can include one CPU percentage for the whole computer. This needs
three things.

1. Server 0.3.4. In a checkout of this repository on the Linux host, run
   `sh android/server/install.sh --upgrade`. The host then reports its own CPU too.
2. Room Left 0.9.12 for Windows or macOS on the computer that shares, or
   `android/server/report.py` from a current checkout.
3. A reading from the last 15 minutes. Turn on **Auto-refresh Devices** there to
   keep it current. Check this after updating a computer from 0.7.0, which shared
   on a timer without that switch.

Otherwise the widget shows **Update** or a dash for CPU. Memory and disk keep working.

## Phones and tablets

- **Android 8+** on ARM64 or x86-64. Install the [current preview APK](../android/README.md#install-on-your-phone).
  Open **Devices**, choose **Connect server** if necessary, and enter the
  copied address. Tap **Check now** to see RAM and storage. To send a reading
  to other devices, enable **Share this phone’s capacity** and tap **Check now**
  again. [Automatic device updates](../android/README.md#refresh-settings) are optional.
  In **Widget devices**, choose which computers to show on the
  [Devices widget](../android/README.md#devices-widget). Its refresh reads the
  phone locally and fetches server reports only if you have selected devices.
  It never uploads a phone reading.
- **iPhone and iPad** on iOS or iPadOS 16+. [Build and sign the app in
  Xcode](../ios/README.md). Connect to the same server to see your
  subscriptions and your other devices. **Share RAM** is
  optional and runs every 12 seconds in the foreground. Disk space appears
  on the device itself. Apple's disk-space rules restrict off-device sharing
  to a local network. A Tailscale connection may use the internet or a relay,
  so the companion sends RAM only.

## Reading the dashboard

Open **Devices** and choose **Check now**, or press **⌘R** on Mac or **F5**
on Windows. In manual mode with sharing enabled, refreshing the full dashboard
sends one capacity report. Refreshing the widget or the Tailscale setup page
never sends one. Automatic sharing follows its own schedule.

The **desktop dashboard** lists RAM and every reported
drive together. Compare **Used**, **Free** and **Total** in GiB. Select a
device for details and use the arrows to step through devices with readings.

In the floating widget, select **Devices** to compare your computer with up
to three other devices per page. The ring shows CPU use on this computer.
The bars show free and total RAM and space on the drive with the smallest
percentage free. When your computer is the only card, up to three more
local drives appear below it.
Select a row to see every drive or expand the widget to see which devices
still need to send a reading.
Press **Esc** in details to return to the widget if you opened the row there.

### Inspect apps on Windows

In Room Left for Windows, choose **Settings → Floating widget → Devices**, open
the widget and press **F5**. The two buttons below your PC show which apps use the most memory
and CPU. With one local drive and no other devices on the list, each button
has room for a second app. After another check, **Free RAM** shows how
much available memory changed since the previous reading. Point at the
RAM meter for the earlier check time.

Click either app button to open **Running apps** sorted by that resource.
You can also select **Top apps** on the dashboard. Search by name or
select **Memory** or **CPU** to reorder the sample. Each bar compares
an app to the largest reading in that column, even during a search.
Windows groups processes with the same app name. Room Left shows up
to 64 groups from your session, including busy apps that use little RAM.
Open **Task Manager** for the full process list.

In manual mode, opening and searching the list reuse the last sample.
**F5** in **Running apps** checks only local app activity. The capacity
timestamp stays unchanged. Press **Esc** to return to your previous view.

<p align="center">
  <img src="widget-devices.png" width="416" alt="Windows widget with a local CPU and memory snapshot, two leading apps and three selected devices">
  <img src="running-apps.png" width="365" alt="Running apps sorted by memory, with a search box, process counts and CPU usage">
</p>

### Reading the app and device measurements

<p align="center">
  <img src="mac-cpu.png" width="416" alt="Mac dashboard with sample readings for Top apps sorted by CPU, including memory footprint and process counts">
</p>

**Top apps** groups processes by app name. Select **Memory** or **CPU** to
sort, then expand from three apps to as many as twelve. CPU usage is a short
sample across all logical cores. One fully busy core on a ten-core Mac
accounts for about 10% of the machine.

- **Mac** shows the memory footprint reported by macOS for processes in your
  user account. Helpers inside an app bundle count toward that app. The CPU
  ring includes system activity, so the listed apps may account for only part
  of it. Open **Activity Monitor** for more detail.
- **Windows** shows processes in your current session and uses private working
  sets when available. Older systems can include shared pages. Open
  **Task Manager** for the full list.

App names and per-app figures stay in memory on the local computer. Room Left
never saves them to disk or sends them to the server. From 0.9.12, a shared
reading includes one CPU percentage for the whole computer.

The desktop keeps snapshots in memory, hides readings older than a day and
starts empty after quitting. With automatic refresh enabled, local readings
update every five seconds while visible and the dashboard checks other
devices every ten seconds. These settings leave Android and Linux schedules unchanged.

- **Available** is space the current user can use. Some volumes share the
  same storage, so adding up drive totals can overstate physical capacity.
  Point at a value in the desktop detail view for the exact byte count.
  Reserved space is free to the filesystem but unavailable to the current user.
  Available, used and reserved add up to the total before rounding.
- **Live** or **Recent** requires an online device and a successful reading no more than
  45 seconds old. **Online** or **Awaiting** without numbers means the device
  still needs to report. **Offline** is Tailscale's status. Grey or dated values
  are previous readings and cannot trigger low-space warnings.
- **Automatic desktop sharing** sends a fresh reading about every 15 seconds. After a
  Tailscale timeout or failed connection it retries after 2 seconds, then 5 seconds,
  then every 30 seconds while the outage continues. A Mac also checks again
  on wake. Sleeping devices cannot send readings.
- **Low** means 10% or less RAM or 15% or less space on any measured drive.
  At 5% or less the warning becomes urgent. Swap is separate. The desktop
  remembers up to five minutes of RAM readings while the page is open.
  Reclaimable memory varies by OS. The Apple RAM estimate adds free and inactive
  pages. Low available memory alone does not diagnose a performance problem.
- **Manage space on the device itself.** Open Task Manager or Storage settings
  on Windows, Activity Monitor or Storage settings on Mac, or Apps or Storage
  settings on Android. On Linux, `df -h` and `free -h` show the local values.
  Room Left cannot delete files, stop processes or run commands on a remote device.

### Command line

The desktop binary accepts `--devices` to open the page. `--capacity` prints
local JSON in bytes. `--capacity --all` makes a read-only query using the
saved server. It includes device names, online status, freshness and samples.
These commands do not trigger provider checks. Keep the output private.

```powershell
& "$env:LOCALAPPDATA\Room Left\roomleft.exe" --capacity --all | Out-String | ConvertFrom-Json
```

```sh
"/Applications/Room Left.app/Contents/MacOS/roomleft" --capacity --all
```

## Data and privacy

The service listens on `127.0.0.1:38761` behind private Tailscale Serve.
Processes on the server can reach that loopback port, so use a trusted host.
The service checks the owner login, HTTPS proxy headers and caller's address
against Tailscale. It rejects tagged devices, other owners, Funnel requests and
claimed device identities. The desktop selects the server by Tailscale node ID.

- `GET /v1/capacity` returns up to 128 visible devices, their Tailscale IDs,
  short names, operating systems, status, last seen time and latest readings.
  The desktop verifies server and viewer IDs and only shows peers its own
  Tailscale session recognizes. When you use a personal list, the Mac and
  Windows apps also check your selected device IDs before displaying readings.
  A new node with the same name needs to be added separately.
- `GET /devices` and `GET /` require the same private identity. The dashboard
  reads only `/v1/capacity` and loads no external scripts, fonts or analytics.
- `PUT /v1/capacity` accepts at most 16 KiB of versioned memory, swap and
  drive counters, and from server 0.3.4 an optional CPU percentage. The desktop
  leaves it out for an older server. It permits up to 32 volumes with generic names, filesystem
  types and removable flags. The server assigns device identity and time.
  Reports exclude personal mount names, disk labels, file lists, processes,
  credentials and AI usage. The capacity feed is separate from `/v1/usage`.
- Only the latest report per device is kept in server memory, for up to
  24 hours. Restarting the service clears the reports. Turning off sharing
  stops future uploads, so a dated reading may remain visible until it expires.
  The desktop saves the server ID and sharing preference with your settings.
  Windows and macOS save each selected node’s ID, short name, OS, nickname,
  icon and color on this computer. Shared reports exclude nicknames, icons and colors.
  Capacity readings stay out of quota history.

## Troubleshooting

| What you see | What to check |
| --- | --- |
| Only this computer | On Mac or Windows, choose **Add device** first. If discovery fails, check Tailscale sign-in, MagicDNS and the local Tailscale CLI. |
| Upgrade requested | Check for `(Devices v1)` on the server, then use the current `--upgrade` installer if needed. |
| Server unavailable | Check the user service, private HTTPS on 8443, both devices' Tailscale access and the current server name. |
| Online without figures | Open Room Left and enable sharing on that device, or run its reporter. |
| Last reading or stale | Keep the reporter running, unlock the phone, or check connectivity. Live badges return after a new report. |
| A drive is missing | Check that it is mounted, readable and local. Network shares, boot helpers and extra views of the same Btrfs or APFS pool are excluded. |
