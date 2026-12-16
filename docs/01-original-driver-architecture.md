# Original Driver — Architecture (Phase 1 Discovery)

Status: **in progress**. Every statement here is backed by an artifact in
`original/` or `original/analysis/`. Items marked *UNVERIFIED* still need
evidence (decompilation or a hardware capture).

## 1. Distribution

| Item | Value | Evidence |
|---|---|---|
| Archive | `AJAZZ_AK820_MAX_PLUS_Tripe_Mode_RGB_Keyboard_Drive_XY_version__V1.0.4.6.rar` | copy in `original/` |
| Installer | Inno Setup 6.3.0, x86, built 2024-07-12 | `7z l`, innounp |
| AppId | `{2B2C9DE9-3259-4376-9A98-322D20FE7F26}` | `installer_contents/install_script.iss` |
| Install dir | `{autopf}\AJAZZ AK820 Max Plus三模RGB版` | install_script.iss |
| App version | 1.0.4.6 | config.xml |
| Vendor | 深圳市黑爵同创电子科技有限公司 (AJAZZ) — "XY" OEM driver family | config.xml, binary name `XYUI.dll` |

The original installer and its unpacked contents are preserved read-only under
`original/`. Nothing is installed or overwritten on the system.

## 2. Components

| File | Role |
|---|---|
| `DeviceDriver.exe` (1,618,296 B, x86 PE, MSVC + MFC 14) | The entire application: UI logic, HID communication, profile/macro storage. `DeviceDriver,1.exe` and `DeviceDriver,2.exe` in the installer are byte-identical (MD5 `438ba538…`). PDB name `DeviceDriver.pdb` (not shipped). |
| `XYUI.dll` | Vendor custom-drawn UI widget library (MDialog, KeyboardCtrl, BatteryCtrl, MComboBox, …). **UI only — no HID code**. |
| `mfc140u.dll`, `msvcp140.dll`, `vcruntime140.dll` | MSVC 2015-2022 runtime. |
| `config.xml` | Device identity: VID/PID per connection mode, HID interface, update URLs. |
| `layouts/kb-k600t.xml` | Keyboard model description: lighting modes + attribute bitmasks, defaults, key matrix (HID usage, `key_index`, `light_index`, row/col, on-screen rect). |
| `db/lightlayer_v1.data` | SQLite 3 DB `t_light_frames(light_id, frameIndex, key_value, rgb_value)` — **pre-rendered per-key animation frames for the on-screen preview only** (19 effects, 102 keys). Not sent to the keyboard (*to confirm via decompile*). |
| `language/1033.lan`, `2052.lan` | UTF-16 INI string tables (English / Simplified Chinese). Effect names are IDs 501-522. |
| `firmware/700N(0X3B4F)defineV9_20230316.exe` | Separate vendor firmware updater. Out of scope; never executed. |
| `skins/theme1/**` | PNG skin assets. |

Statically linked into DeviceDriver.exe: SQLite (wxSQLite3 with cipher
support), a hidapi-style HID layer (`VHidev`, `HidUsbFilter::MonitorProxy`),
WinINet (update download).

## 3. Device identity (config.xml)

| Mode value | Description | VID | PID | HID interface used |
|---|---|---|---|---|
| 0 | USB (wired) | `1A2C` | `A036` | `MI_02` |
| 2 | 2.4 GHz dongle ("TYPE_A") | `1A2C` | `8FFF` | `MI_03` |

There is **no Bluetooth entry**. The binary contains the BLE HID service UUID
`00001812-0000-1000-8000-00805F9B34FB` (*purpose UNVERIFIED — likely only
presence detection*), but the configuration declares no Bluetooth device to
open. Language string 197 ("Switch USB connection and reopen driver to detect
firmware upgrade") also shows the app treats USB as the primary channel.

## 4. Host-side storage (from strings; to confirm by decompile)

* `db\%s_data_v1.db` under `\%s Files\` — per-device SQLite DB (profiles,
  macros, key maps).
* Registry `SOFTWARE\%s` — app settings (`sleeptime`, `key_responsetime`,
  `exit_mode`, language).
* `SOFTWARE\Microsoft\Windows\CurrentVersion\Run` → `DeviceDriver.exe` — "Auto Run".
* Profile / macro export as XML (`profileinfo`, `keyitems`, `macroinfo`, …).

## 5. HID I/O layer (from disassembly)

* Device enumeration: `SetupDiGetClassDevsA` + `HidD_GetHidGuid` + `CM_Get_Device_Interface_ListW`;
  match by VID/PID, interface (`MI_xx`) and usage page/usage
  (`"looking for our HID device (with UP=0x%04X and Usage=0x%02X)"`).
* Writes: `WriteFile(handle, buf, OutputReportByteLength, …)` where the
  caller's buffer is **0x41 = 65 bytes** (report ID + 64-byte payload), zero-padded
  to the device's output report length (function at `0x441250`).
* Reads: overlapped `ReadFile` (`0x441385`, `0x44fbc3` …).
* `HidD_SetFeature` / `HidD_GetFeature` appear only as strings (resolved
  dynamically) — *whether feature reports are used is UNVERIFIED*.

## 6. Features exposed by the original UI

From the language table and layout:

* **Lighting** — 17 enabled hardware effects (IDs below), brightness 0-5,
  speed 0-5, direction (for effects with the direction attribute), colour
  (palette of 8 + "colourful"/rainbow), Custom per-key mode (mode 24), Music
  rhythm (mode 22) and Screen-colour rhythm (mode 23) — the last two are
  host-driven streaming modes.
* **Key mapping** — top layer and Fn layer; key types: default, disable,
  macro, mouse, multimedia, function shortcuts, open app/website/text/file
  (host-side actions). Max 12 actions per key, 60 recorded macro actions.
* **Macros** — recorder, delays, repeat count, import/export XML.
* **Profiles** — up to 200 configurations, import/export.
* **System** — sleep time (5/15/30 min/never), key response time (3 levels),
  disable Win key / Alt+F4 / Alt+Tab, reset keyboard, factory reset, auto-run,
  close-to-tray, software & firmware update check.
* **Status** — connection mode icon (USB / 2.4G), battery level & charging.

### Lighting modes (layouts/kb-k600t.xml + 1033.lan)

| mode | name (lang id) | attribute |
|---|---|---|
| 1 | Left and right ripples (501) | 71 |
| 2 | Starry dots (502) | 3 |
| 3 | Up and down ripples (503) | 71 |
| 4 | Bidirectional ejection (504) | 67 |
| 5 | Spectral cycle (505) | 3 |
| 6 | Kaleidoscope (506) | 71 |
| 7 | Static constant light (507) | 65 |
| 8 | Overall breathing (508) | 67 |
| 9 | Cross operation (509) | 71 |
| 11 | Single key breathing (511) | 67 |
| 12 | "Jiangshan picture scroll" (512) | 67 |
| 15 | Top three, bottom three (515) | 67 |
| 16 | Rain falling (516) | 67 |
| 17 | Windmill (517) | 67 |
| 18 | Sine wave (518) | 67 |
| 19 | Galloping horse (519) | 71 |
| 22 | Music rhythm (100) | 512 |
| 23 | Screen light rhythm (101) | 1024 |
| 24 | Custom mode (522) | 256 |

Modes 10, 13, 14, 20 are commented out in the layout (not offered).
Attribute bit meaning (*hypothesis from pattern, to confirm*): bit0 brightness,
bit1 speed, bit2 direction, bit6 colour, bit8 custom, bit9 music, bit10 screen.
Defaults: mode 1, brightness 5/5, speed 4/5.
