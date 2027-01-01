[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Version](https://img.shields.io/badge/version-2.5.0-blue)
![Rust](https://img.shields.io/badge/rust-1.70+-orange)

# cosmic-connect

KDE Connect in your COSMIC panel. One click to your phone.

Star the repo if you use it.

## Screenshots

<table>
  <tr>
    <td><b>Applet in the panel</b></td>
    <td><b>Popup with status, quick actions, notifications, and Text sharing</b></td>
    <td><b>File sharing with PC folder access</b></td>
  </tr>
  <tr>
    <td><a href="screenshots/panel.jpeg"><img src="screenshots/panel.jpeg" width="250"></a></td>
    <td><a href="screenshots/popup-text.png"><img src="screenshots/popup-text.png" width="250" alt="COSMIC Connect popup with device header, quick actions, notifications, and Text sharing"></a></td>
    <td><a href="screenshots/popup-files.png"><img src="screenshots/popup-files.png" width="250" alt="COSMIC Connect File tab with Screenshot, Choose files, and PC folder access"></a></td>
  </tr>
</table>

## Features

- Show status, battery, cellular network, and signal for the selected device
- Switch between a detailed panel readout and a compact icon-only panel
- Open the paired phone in KDE Connect Messages
- Ring or ping your phone to find it
- See now-playing media info
- Drag the now-playing slider to seek on your phone
- Expand, dismiss, and reply to phone notifications
- Share from Send tabs for text, URLs, and files
- Drop local files on the panel icon, review the destination, and confirm the send
- Click **Screenshot** in the File tab to capture and review an image through the desktop portal
- Allow the phone PC folder access and revoke all folder access from the File tab
- Check outgoing progress and retry from **Device details** during the current session
- See recent incoming and missed calls, and open the paired phone in KDE Connect SMS
- Control clipboard alert previews, compact panel, and fallback floating island in **Device details → Panel**
- Receive files with transfer progress and open them
- Browse device files over SFTP
- Accept pairing requests and unpair with confirmation

The fallback floating island stays on standby when COSMIC Live Alerts is active, so
alerts are not shown twice. Phone actions use the KDE Connect daemon over D-Bus. You
need KDE Connect on both ends. Hiding clipboard previews affects applet alerts only.
KDE Connect controls clipboard synchronization.

## Install

### Quick start

```bash
git clone https://github.com/AceMythos/cosmic-connect && cd cosmic-connect && make deps && make install
```

`make deps` installs system packages and Rust (first run only).
`make install` clones the patched KDE Connect fork, builds it,
installs it system-wide, builds the applet, and restarts the daemon.

### Manual

```bash
sudo apt install cmake extra-cmake-modules libkf5kio-dev \
    libkf5notifications-dev libkf5dbusaddons-dev libkf5config-dev \
    libkf5coreaddons-dev libkf5i18n-dev qtbase5-dev qttools5-dev \
    qml-module-org-kde-people qml-module-qtmultimedia \
    git build-essential wl-clipboard sshfs

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

git clone https://github.com/AceMythos/cosmic-connect
cd cosmic-connect
make install
```

Add COSMIC Connect to your panel: COSMIC Settings -> Desktop -> Panel.

Verify the patched daemon is running:
```bash
pgrep -a kdeconnectd
```

## Requirements

- Rust 1.70+, libcosmic, D-Bus, wl-paste
- Build deps: `cmake extra-cmake-modules libkf5kio-dev libkf5notifications-dev libkf5dbusaddons-dev libkf5config-dev libkf5coreaddons-dev libkf5i18n-dev qtbase5-dev qttools5-dev`
- Runtime deps: `sshfs` for file browsing, `wl-clipboard` for clipboard support

<details>
<summary>Patched KDE Connect fork internals</summary>

The Makefile clones a [patched fork](https://github.com/AceMythos/kdeconnect-fork/tree/v23.08.5-patched) and installs it. The patches add:

### Transfer progress D-Bus signals

The patched share plugin exposes the following progress signals:

| Signal | Args |
|---|---|
| `transferStarted` | `transferId, fileName, totalBytes` |
| `transferProgress` | `transferId, bytesTransferred, totalBytes, percent` |
| `transferFinished` | `transferId, url` |
| `transferFailed` | `transferId, errorCode, errorString` |
| `uploadStatus` | `id, sent, total, state, name` (4-arg form also accepted) |

Outgoing LAN progress requires `shareTracked(url, id)` from fork commit `748fa11cf`
or later. **Sent** means the laptop finished writing the upload. The phone does
not acknowledge saving the file. Older daemons use `shareUrls` and show
**Unconfirmed**. Check the destination before resending to avoid duplicates.
Retry checks the source size and modification time. Select changed files again.

### Native notification suppression

The fork blocks KDE Connect's desktop notifications for file transfers and pairing requests. cosmic-connect handles those inline.

</details>

## Project structure

`src/backend/mod.rs` -- D-Bus client for `org.kde.kdeconnect`. Async calls for device list, actions, subscriptions.

`src/model.rs` -- data shapes: `Device`, `DeviceType`, `ActionType`.

`src/app.rs` -- applet lifecycle, per-device state and signal handling. A five-second
device check handles reconnection and schedules periodic reconciliation.

`src/recovery.rs` -- listens for wake-up and NetworkManager connectivity signals.
If the selected phone is offline, the applet requests discovery and retries on
regular device checks. After three short retries it returns to the normal
discovery interval (30 seconds with the popup open, 120 seconds closed).
The periodic checks still run if the system signals are unavailable.

`src/uploads.rs` -- local file checks, screenshot capture and outgoing transfer state.

`src/main.rs` -- runs the COSMIC applet loop.

## Comparison

| Project | Approach | Depends on | Transfer progress | Notification suppression | SMS merge |
|---|---|---|---|---|---|
| **cosmic-connect** | D-Bus wrapper | Patched KDE Connect fork | Yes | Yes | No |
| [cosmic-ext-connected](https://github.com/nwxnw/cosmic-ext-connected) | D-Bus wrapper | Stock KDE Connect daemon | No | No | Yes |
| [cosmic-utils/kdeconnect](https://github.com/cosmic-utils/kdeconnect) | Native Rust reimplementation | None | No | N/A | No |
| [olafkfreund/cosmic-ext-connect](https://github.com/olafkfreund/cosmic-ext-connect-desktop-app) | Native Rust + Android app | Own protocol | No | N/A | No |

## Known issues

- Transfer progress and notification suppression need the [patched KDE Connect fork](#install) (built by `make install`)
- File and screenshot dialogs require working desktop portals. Drops require `text/uri-list` and regular local files.
- Wayland-only (uses wl-paste)
- Messages opens `kdeconnect-sms` through the phone's SMS plugin. Phone permissions and the desktop client are required.

## Contributing

Bug reports and PRs welcome. Test against live D-Bus before submitting.
