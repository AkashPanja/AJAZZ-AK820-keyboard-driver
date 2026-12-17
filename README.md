# AK820 Control

An unofficial, open-source replacement for the AJAZZ driver for the
**AJAZZ AK820 MAX PLUS** tri-mode RGB keyboard, written in Rust.

It fixes the main problem with the original driver: **custom per-key colours
disappear when the keyboard is switched off or changes connection mode.** AK820
Control remembers your lighting and sends it back to the keyboard automatically.

> Not affiliated with or endorsed by AJAZZ. Use at your own risk. The app only
> sends commands that were traced from the original driver and tested on real
> hardware (see [docs/02-protocol.md](docs/02-protocol.md)). It never writes
> firmware.

![Home](docs/screenshots/home.png)

| Lighting effects | Gradient editor |
|---|---|
| ![Effects](docs/screenshots/lighting-effects.png) | ![Gradient](docs/screenshots/gradient-editor.png) |

| Profiles | Settings |
|---|---|
| ![Profiles](docs/screenshots/profiles.png) | ![Settings](docs/screenshots/settings.png) |

## Features

- **Onboard effects:** all 16 built-in effects, with brightness, speed, direction
  and colour. These are stored in the keyboard and survive power-off.
- **Custom per-key colours:** a Photoshop-style colour picker. Select keys the
  way you select files (see [Using it](#using-it)).
- **Gradients:** rainbow, two-colour and three-colour, in five directions.
  Preview first, then Save.
- **Automatic restore:** custom colours and gradients are sent again when the
  app starts, when the receiver reconnects, and on the first keypress after the
  keyboard was off or idle.
- **Profiles:** create, duplicate, rename and delete them. Each connection (2.4 GHz
  receiver, USB cable) can use a different profile.
- **Keyboard settings:** sleep time and response time.
- **Battery:** shows the battery level and sends a Windows notification while it
  is low. Threshold (default 20 %) and interval (default 30 min) can be changed.
- **Windows 11 look:** light and dark themes, tray icon, start with Windows,
  a single running instance.
- **Imports your old setup:** custom colours from the AJAZZ driver's database
  (read-only).

## Supported hardware

| Connection | IDs | Status |
|---|---|---|
| 2.4 GHz receiver | `1A2C:8FFF` | **Tested** |
| USB cable | `1A2C:A036` | Supported in code, **not yet tested on hardware** |
| Bluetooth | – | Not supported (the keyboard has no control channel over Bluetooth, and neither does the original driver) |

Windows 10/11, 64-bit.

## Install

### Installer (recommended)

1. Download `AK820Control-x.y.z-setup.exe` from the
   [Releases](../../releases) page.
2. Run it. No administrator rights are needed; it installs for your user only.
3. Leave **Start with Windows** ticked if you want your lighting restored after a
   restart.
4. Open it from the Start menu: press **Win** and type **AK820 Control**.
   The app lives in `%LOCALAPPDATA%\Programs\AK820 Control`. If it is already
   running, it also sits in the tray (the ^ arrow next to the clock).

### Portable

Download `AK820Control-x.y.z-portable.zip`, unzip it anywhere and run
`AK820Control.exe`.

The portable version does **not** appear in Windows Search, because Windows
only lists apps that have a Start-menu shortcut. To add one, right-click
`AK820Control.exe` and choose **Pin to Start** (or **Show more options → Pin
to Start**), or use the installer instead.

> **Close the AJAZZ driver first.** Two programs talking to the keyboard at once
> can conflict. AK820 Control pauses itself while `DeviceDriver.exe` is running.
> You don't need to uninstall the AJAZZ driver.

## Using it

- **Home:** shows your keyboard with its current lighting, plus battery and
  connection. Click the keyboard to open its settings.
- **Lighting → Effects:** click an effect; it applies immediately.
- **Lighting → Custom:**
  - Click a key to select it.
  - **Ctrl+click** adds or removes a key.
  - **Shift+click** selects a range.
  - **Drag** on empty space draws a selection box; Ctrl+drag adds to it.
  - **Ctrl+A** selects all keys; **Esc** clears the selection.
  - Pick a colour: every selected key takes it. Black turns a key off.
  - Press **Save** to send the colours to the keyboard and store them.
- **Lighting → Gradient:** choose a style and direction. Click a colour stop,
  then pick its colour. **Save** sends it; **Discard** goes back.
- **Profiles:** choose which profile the 2.4 GHz receiver and the USB cable use.
- **Settings (gear icon):**
  - theme;
  - start with Windows;
  - tray behaviour;
  - how long a pause triggers a re-send of custom lighting (default 20 s);
  - low-battery notification, with a Test button.

### Why the app should keep running

The keyboard's firmware does not store custom per-key colours when it is
switched off, and the receiver gives no signal when the keyboard is switched
on. So the app stays in the tray and re-sends your colours on the first keypress
after the keyboard was off. This uses almost no resources. Onboard effects don't
need this; the keyboard keeps them.

The full analysis is in
[docs/03-rgb-persistence-root-cause.md](docs/03-rgb-persistence-root-cause.md).

## Troubleshooting

- **Can't find it in Windows Search:** you are probably running the portable
  exe. Install it with the setup file, or pin the exe to Start (see above).
- **Lighting doesn't change:** close the AJAZZ driver (`DeviceDriver.exe`).
  AK820 Control pauses while it runs.
- **Custom colours gone after switching the keyboard on:** press any key. The
  app re-sends them on the first keypress after a pause. The app must be
  running (check the tray).
- **Nothing happens when starting it a second time:** only one copy runs at a
  time. Starting it again brings the existing window forward; look in the tray.

## Uninstall

- **Installer version:** Settings → Apps → Installed apps → *AK820 Control* →
  Uninstall. This also removes the start-with-Windows entry.
- **Portable version:** turn off *Start with Windows* in the app's Settings,
  quit from the tray icon, then delete the folder.
- Your settings stay in `%APPDATA%\AK820Control` so a reinstall restores your
  profiles. Delete that folder to remove them too.

## Not available (on purpose)

- **Key remapping:** the command exists in the original driver, but how it
  writes to the keyboard's key table has not been verified. A wrong write could
  leave keys unusable, so remapping is disabled. Use the AJAZZ driver for it.
- **Windows Dynamic Lighting:** the keyboard does not provide the LampArray
  interface that Windows needs.
- **Reading the current colours back from the keyboard:** the firmware has no
  command for it.

## Build from source

You need Rust (stable, `x86_64-pc-windows-gnu` or `-msvc`) and, for the GNU
toolchain, MinGW (`windres`) on `PATH`.

```powershell
cd app
cargo test --workspace
cargo build --release -p ak-app
# app\target\release\AK820Control.exe
```

Installer (needs [Inno Setup 6](https://jrsoftware.org/isinfo.php)):

```powershell
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" installer\ak820-control.iss
```

### Layout

| Path | What |
|---|---|
| `app/crates/ak-protocol` | Packet builders, effect table, key layout, gradient renderer (no I/O, unit-tested) |
| `app/crates/ak-device` | HID access via `hidapi`: find the keyboard, send/retry, status, the verified restore sequence |
| `app/crates/ak-app` | The Slint UI, device thread, config (atomic writes with backup), tray, notifications |
| `docs/` | Protocol, original-driver analysis, root cause of the RGB bug, hardware test report |
| `tools/re/` | Python scripts used for reverse engineering and hardware tests |
| `installer/` | Inno Setup script |

## Documentation

- [Original driver architecture](docs/01-original-driver-architecture.md)
- [USB HID protocol](docs/02-protocol.md)
- [RGB persistence: root cause and fix](docs/03-rgb-persistence-root-cause.md)
- [Hardware test report](docs/05-test-report.md): what is verified and what isn't

## Contributing

Test reports are especially welcome for **USB-cable mode** and for other
AK820 variants. Please include the device IDs shown under *Device info*, and
attach `%APPDATA%\AK820Control\app.log`.

## License

MIT. See [LICENSE](LICENSE).
