# AK820 MAX PLUS — HID Protocol (device_type 301)

Source of truth: decompiled `DeviceDriver.exe` 1.0.4.6 (REA + Ghidra 12.2,
pseudocode in `work/decomp/functions/<address>.c`) and hardware probes logged in
`docs/05-test-report.md`. Each fact lists its evidence. **Verified (HW)** means
it was observed on the real keyboard.

## 1. Transport

| Mode | VID:PID | Command interface | Evidence |
|---|---|---|---|
| USB wired | `1A2C:A036` | `MI_02` (config.xml) — usage page *to confirm on USB* | config.xml |
| 2.4 GHz dongle | `1A2C:8FFF` | `MI_00`, usage page `0xFF02`, usage `0x02`, input 65 B, output 65 B, no feature | **Verified (HW)** `tools/re/hidcaps.py` |
| Bluetooth | (BLE HID, path contains `00001812-0000-1000-8000-00805F9B34FB`) | **none** — the original driver explicitly skips BLE device paths on `DBT_DEVICEARRIVAL` | `0x41d800` |

The dongle's `MI_03` exposes keyboard/consumer/system collections and a 4-byte
vendor input collection (`0xFF01`); it has no output path. The
`hid_interface="…MI_03"` value in config.xml is used only to identify the
dongle, not for commands.

No collection uses usage page `0x59` (HID LampArray), so **the firmware does not
support Windows Dynamic Lighting natively** — **Verified (HW)**.

### Framing
* Host → device: HID **output report**, report ID `0x00`, 64-byte payload
  (`WriteFile` of 65 bytes). Retried once after 10 ms (`0x43f900`) or 32 ms
  (`0x43f820`) if the write fails.
* Device → host: HID **input report**, 64-byte payload (`hid_read`).
* Every vendor payload starts with the magic `AA 55 CC 33`, then a command
  byte. Payload bytes not listed below are zero.
* The original driver sleeps 10–200 ms between commands (values noted per
  command). Commands are serialized through a single queue drained on a UI
  timer (`0x428010`).

### Feature-report path (not used by this keyboard)
`0x43f740` / `0x43f6c0` use `HidD_SetFeature`/`HidD_GetFeature` with `07 FA/FB …`
packets. They are only reached for `device_type` 201–299; this keyboard is
`301` (config.xml), so it takes the `AA 55 CC 33` paths.

## 2. Commands (payload offsets, 0 = first byte after report ID)

| Cmd | Payload | Direction | Purpose | Evidence |
|---|---|---|---|---|
| `0x04` | `[5]=layer+1 [6]=key_index [7]=value` | write | Remap one key (skipped for types 0/3/7) | `0x410590` |
| `0x04` | variant with macro data | write | Macro key assignment | `0x4106b0`, `0x4108c0` |
| `0x07` | `[5]=mode−1 [6]=brightness−1 [7]=speed−1 [8]=direction [9]=colorindex` | write | **Set lighting effect** | `0x411130` (instruction-level, see §3) |
| `0x08` | – | write | Reset keyboard (UI refreshes key/light/config after) | `0x411270` ← queue item 12 |
| `0x09` | – | write, reads reply (500 ms) | Prepare custom per-key upload (sent only when a flag is set, e.g. leaving music mode) | `0x429ed0` |
| `0x0A` | – | write, no reply | System action from control id `0x6A` (*meaning to verify; reset family*) | `0x421e30` |
| `0x0B` | `[5..6]=0` | write | Enter custom (per-key) light mode; sent right after cmd 07 with mode 24 | `0x411130` |
| `0x0C` | `[5]=sleep option` | write | Sleep time (5/15/30 min/never) | `0x411d10` ("sleeptime") |
| `0x0D` | `[5]=response option` | write | Key response time (3 levels) | `0x411e50` ("key_responsetime") |
| `0x0E` | – | write + read | **Battery query.** Reply `AA 55 CC 33 0E <pct> <link>` | `0x410090`; **Verified (HW)**: `… 0E 4B 01` = 75 %, keyboard linked |
| `0x0F` | – | write | Clear key-map before full resync | `0x410140`, `0x428450` |
| `0x10` | – | write | Fn layer switch off | `0x418c70` ("fn_switch") |
| `0x10` | `[5]=0x01` | write | Fn layer switch on | `0x418d40` |
| `0xF6`…`0xFB` | `[5..58]` = 54 bytes RGB | write | **Custom per-key colour data**, 6 chunks × 18 LEDs = 108 LEDs, `R,G,B` at `light_index*3` | `0x429ed0` |
| `0x33` (raw) | streaming frames | write | Music / screen-rhythm real-time frames (host-driven) | `0x427980` |

Unsolicited/any `AA 55 CC 33` input report: byte `[6]` ≠ 0 marks the keyboard
as online behind the dongle (`0x43fb00`). Connection mode is computed in
`0x43f350`: 0 = USB interface online, 2 = dongle interface online.

## 3. Lighting command 0x07 in detail

Record loaded from `t_light_data` (`SELECT * … WHERE profile=? AND mode=?`,
`0x4067c0`) into a struct at `ebp-0x88`; packet at `ebp-0x54`:

```
0x4111ac mov [ebp-0x54], 0x33cc55aa   ; AA 55 CC 33
0x4111bb mov [ebp-0x50], 7             ; cmd
0x4111b3 mov [ebp-0x4f], mode-1
0x4111bf mov [ebp-0x4e], brightness-1  ; struct +0x10
0x4111c7 mov [ebp-0x4d], speed-1       ; struct +0x14
0x4111cd mov [ebp-0x4c], direction     ; struct +0x18
0x4111d5 mov [ebp-0x4b], colorindex    ; struct +0x20
call 0x43f900(read_reply = 0)          ; fire-and-forget
```

* `mode`: layout ids 1–9, 11, 12, 15–19 (effects), 22 music, 23 screen, 24 custom.
* `brightness`, `speed`: UI sliders 1–5 (layout `brightness_max`/`speed_max`
  override, `0x41b4a0`) → wire 0–4. There is no "off" value in this command.
* `direction`: 0 or 1 (`0x420b90`).
* `colorindex`: 0–7 from the eight colour buttons (`0x420d40`); database
  defaults store `colorful=1, colorindex=7`, so **7 = rainbow/colourful**.
  Mapping of 0–6 to colours: *to verify on hardware*.
* `colorful` and the free RGB `color_value` are **not transmitted** — the RGB
  picker in the original UI only changes the on-screen preview for onboard
  effects.

## 4. Effects (layout `kb-k600t.xml`)

See `docs/01-original-driver-architecture.md` §6 for the table. Attribute bits
(from the layout + which UI controls are enabled): 1 brightness, 2 speed,
4 direction, 64 colour, 256 custom, 512 music, 1024 screen.

## 5. Host-side storage (original driver)

`%LOCALAPPDATA%\Device Driver Files\db\AJAZZ AK820 Max Plus三模RGB版_data_v1.db`
(SQLite): `t_light_data`, `t_key_light_data` (per-key `COLORREF 0x00BBGGRR`),
`t_configdata` (sleeptime, key_responsetime, fn_switch, …), `t_profile_data`
(3 profiles), macros, music layer. Light data exists for profile 1 only and
has **no connection-mode dimension**. Registry `HKCU\SOFTWARE\AJAZZ AK820 Max
Plus三模RGB版` stores only `LCID`.

## 6. Unknowns (need hardware)

1. USB-mode command interface usage page/report sizes.
2. Whether cmd 07 / custom per-key data are stored in keyboard flash.
3. Whether the firmware keeps separate lighting per connection mode.
4. Whether the keyboard replies to cmd 07/0B/F6-FB (useful for verification).
5. `colorindex` 0–6 colour order.
6. Exact meaning of cmd 08 vs 0A (both reset-type; will **not** be sent during tests).
