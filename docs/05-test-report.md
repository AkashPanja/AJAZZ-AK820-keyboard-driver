# Hardware Test Report

Keyboard: AJAZZ AK820 MAX PLUS, via 2.4 GHz dongle `1A2C:8FFF`
(manufacturer string "Shinetek Technology"). The original driver was closed
during the tests. Tool: `tools/re/ak.py`.

| # | Date | Test | Result |
|---|---|---|---|
| H1 | 2026-12-16 | Enumerate HID collections (read-only) | Command interface = MI_00, UP 0xFF02, 65 B in/out. No LampArray (0x59) → no native Windows Dynamic Lighting. |
| H2 | 2026-12-16 | Battery query cmd 0x0E | Reply `AA 55 CC 33 0E 4B 01` → 75 %, link up. Reply arrives twice (6 ms, 61 ms). |
| E5 | 2026-12-16 | cmd 0x07 static, colorindex 0 | Applied; **no acknowledgement** from keyboard. |
| E6 (partial) | 2026-12-16 | colorindex 0 | **Red** (user observed). Index 7 = rainbow (DB default). 1–6 still to map. |
| E1 | 2026-12-16 | Power-cycle keyboard after cmd 0x07 over 2.4 GHz | **Static red retained** → firmware stores onboard effects (cmd 07) in non-volatile memory. |
| obs | 2026-12-16 | Passive listen 60 s | Dongle emits an unsolicited `0E` status report every ~5.5 s. Link byte stayed `01` throughout the power cycle, so the dongle's link flag (or its cache) is **not** a reliable "keyboard off" signal at this rate. |
| E2a | 2026-12-16 | Custom per-key: 07(mode 24) + 0B + F6–FB chunks, **no 09**, then power-cycle | Colours shown, then **lost**; after power-on all LEDs dark while keyboard types normally. |
| E2b | 2026-12-16 | After power-on: chunks only / 0B + chunks / 07 + 0B + chunks (no 09) | Keyboard stays **dark** in every case. |
| E2c | 2026-12-16 | Original driver "Save" on custom page (sends 09 + chunks, first upload of its session), power-cycle | Colours **restored and survived** power cycle. |
| E2d | 2026-12-16 | Our tool: 09 + rainbow gradient chunks, power-cycle | Gradient shown and survived once. **Did not repeat**: later 09 + chunks uploads (incl. the Save sequence, E8) were lost on power-off. Custom colours must be re-pushed by the app. |
| obs2 | 2026-12-16 | Status query while keyboard switched **off** | Dongle still answers `0E 4F 01` (79 %, link=1) → dongle replies from cache; **power-on/off of the keyboard is not observable on the vendor channels** (MI_00 FF02, MI_03 FF01 silent). |
| E7 | 2026-12-16 | Custom restore after power-on: 07(static)+07(24)+0B+chunks | **Colours back** (PASS). This is the restore sequence the app uses. |
| E8 | 2026-12-16 | 0A after chunks (Save) | **Lost** on power-off → custom per-key colours are not reliably persistent on this firmware. |
| E9 | 2026-12-16 | Power-on signal over 2.4G | No report at power-on; first keypress is the earliest signal (Raw Input, timestamps only). |
| E10 | 2026-12-17 | Restore after power-on with 07(mode 11 single-key breathing)+07(24)+0B+chunks instead of 07(static) | **Colours back, no red flash** (user confirmed). The static step showed red (colour index 0) for ~100 ms before the colours; mode 11 starts with all LEDs off. The app uses this sequence from 0.1.1; re-checked with the installed 0.1.1 after a power cycle + keypress (no flash, user confirmed). |

## Still to run
* E3/E4: switch 2.4 GHz → USB → Bluetooth and observe whether lighting differs per mode.
* E6: colour indexes 1–6.
* USB-mode interface caps (H1 on PID A036).
* Restore the user's original custom per-key layout from `original/userdata_backup/`.

## AK820 Control (Rust app) on hardware, 2.4 GHz receiver

| # | Date | Test | Result |
|---|---|---|---|
| A1 | 2026-12-16 | App start with keyboard on | Profile lighting sent automatically (log). |
| A2 | 2026-12-16 | Effect change from the Effects list | Applied immediately on click (user confirmed after fix). |
| A3 | 2026-12-16 | Gradient after keyboard power-off/on, app running | First keypress after an idle gap re-sends the gradient (log: 8 re-sends). Same command sequence as E7, which passed by eye. |
| A4 | 2026-12-16 | 2.4 GHz → USB → 2.4 GHz switch | Firmware clears custom colours (seen by eye). The app's re-send on the first keypress covers this case; not separately re-tested with the app. |
| A5 | 2026-12-16 | Original AJAZZ driver running | App pauses itself (no conflicting writes). |
| A6 | 2026-12-16 | Second app instance | Brings the first window forward; no second device writer. |
| A7 | 2026-12-16 | Battery reading | Status chip shows the 0x0E reply (e.g. 73 %). |

**Not yet verified on hardware:** USB-cable mode (PID `A036`), Bluetooth (no
vendor channel; not supported), restore after a Windows restart via autostart,
the low-battery notification firing below the threshold (only the Test button
path exists), the colour indexes 1–6 of onboard effects.
