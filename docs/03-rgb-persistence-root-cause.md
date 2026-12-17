# RGB Persistence Bug — Root-Cause Analysis

Status: code-level causes **confirmed from the binary**; firmware storage
behaviour **pending hardware experiments** (§3). Evidence is cited by function
address in `work/decomp/functions/`.

## 1. Defects confirmed in the original driver

### D1 — Lighting is never re-applied on connect, reconnect, startup or mode change
The connect handler `0x41d290` only updates the UI and enqueues *read*
operations (queue items 0xF / 0x10 firmware versions, 5 battery/status). The
lighting command (queue item 9 → `0x411130`) is enqueued only by UI handlers
when the user changes a lighting control (`0x420890`, `0x420a10`,
`0x420b90`, `0x420d40`, `0x420eb0`, `0x41fcb0`, `0x421020`). Nothing sends the
stored configuration when the keyboard (re)appears.

**Consequence:** if the keyboard loses or never received the state, the driver
never corrects it. The database still says the setting is active, so the UI
shows a configuration the keyboard is not running.

### D2 — Writes are fire-and-forget, database updated before the device
Handlers write `t_light_data` (`UPDATE … WHERE profile=? AND mode=?`,
`0x406480`) *before* the command is queued. `0x411130` sends cmd 07 through
`0x43f900` with `read_reply = 0`. Success only means the HID `WriteFile`
reached the dongle; there is no acknowledgement. Over 2.4 GHz the dongle
accepts reports even when the keyboard is asleep or out of range (the dongle
itself reports link state in byte `[6]` of `AA 55 CC 33` replies, which is
not checked before writing lighting).

**Consequence:** a change made while the RF link is down is silently lost but
recorded as applied.

### D3 — Custom mode (24) needs a multi-step sequence that is easily broken
Custom lighting = cmd 07 (mode 24) → cmd 0B → (optional cmd 09) → six chunk
packets F6–FB with no delay but 3 ms. If any chunk write fails, the loop
`break`s (`0x429ed0`) with no retry and no report to the user. Your active
mode in the original database **is** custom mode (status=1 on mode 24).

### D4 — Bluetooth is deliberately unsupported
`0x41d800` skips any device path containing the BLE HID service UUID. The
driver can never apply or restore lighting over Bluetooth.

### D5 — No per-connection-mode configuration
`t_light_data` has no connection-mode column; only profile 1 has light rows.
If the firmware keeps separate state per mode (see §3), the driver has no way
to model it.

### D6 — Custom colours are committed only once per driver session (PRIMARY CAUSE, verified on hardware)
Per-key colours become persistent only when the upload is preceded by
**cmd 0x09** (E2c, E2d). `0x429ed0` sends 0x09 only while flag `+0x42674`
is set; the flag is set at startup (`0x412520`) and when entering music/screen
mode (`0x4203f0`), and cleared after the first upload. Every later custom edit
in the same session is uploaded **without** 0x09, is held only in volatile
memory and disappears at the next keyboard power-off/sleep/mode switch. In
addition, selecting custom mode via `0x411130` sends 07 + 0B and an upload
without 0x09, after which the keyboard comes back **dark** on the next power-on
(E2a/E2b).

**Fix:** always send 0x09 before every per-key upload that should persist.

## 2. What the fix is (independent of firmware behaviour)

1. Store lighting per connection mode in a versioned, atomically-written host
   configuration.
2. On every device arrival, mode change, wake (dongle link 0→1), app start and
   Windows resume: wait until the keyboard is ready (battery/status query
   answers with link = 1), then send the full lighting sequence for that mode.
3. Treat a write as applied only after the transport succeeded **and** a
   follow-up status query round-trips; retry with back-off; surface the real
   state in the UI.
4. For custom mode: send the full sequence atomically under the device lock,
   retry the whole sequence on any chunk failure.
5. Never update the "applied" timestamp until step 3 passes.

## 3. Hardware experiments still required

| # | Experiment | Answers |
|---|---|---|
| E1 | Set static mode via cmd 07, power-cycle the keyboard (switch off/on) | Does the firmware store onboard effects in flash? |
| E2 | Same with custom per-key colours | Does it store per-key data in flash? |
| E3 | Set different effects on 2.4 GHz, switch to USB and back | Are lighting states per connection mode? |
| E4 | Observe lighting after switching to Bluetooth | Does BT mode show the last 2.4G/USB state? |
| E5 | Send cmd 07 with read-reply enabled | Does the keyboard acknowledge lighting writes? |
| E6 | Set colorindex 0–7 on static mode | Palette order |

The original driver must be closed during these experiments (it polls the
keyboard and would interleave commands).

## Update (2026-12-16): runtime trace and revised conclusion

The original driver was traced with Frida (`tools/re/trace_original.py`,
log `original/analysis/trace_save_flow.log`). Findings:

- Selecting Custom sends `07(mode 24) 0B 09 F6..FB`. The Save button sends
  `0x0A` after the chunks. Music/screen modes stream `09` + `F0..F5` frames.
- **Custom per-key colours do not survive a power-off reliably on this firmware,
  whatever the sequence.** Tested and lost on power-off: `07+0B+09+chunks`,
  `07+09+chunks`, `09+chunks`, `07+0B+chunks+0A` (the exact Save sequence).
  The single earlier "gradient survived" result did not repeat.
- A 2.4G→USB→2.4G mode switch also clears the custom colours.
- Onboard predefined effects (cmd 07, e.g. static red) do persist.
- No command reads the lighting back; the only readable state is `0E`
  (battery/link). The dongle answers `0E` from cache while the keyboard is off.
- After power-on, re-sending `07(24)+0B+chunks` alone can leave the keys dark
  (the firmware treats an unchanged mode as a no-op). **Reliable restore:
  `07(static)` → `07(24)` → `0B` → `F6..FB`.** Verified on hardware.
- Power-on is not signalled over 2.4G (no vendor report, no empty keyboard
  report). The first keyboard input report (Raw Input, timestamps only) after an
  idle gap is the earliest usable signal.

**Revised fix (D6):** the app keeps the custom layout as the source of truth and
re-pushes it with the reliable restore sequence on: app start, device arrival,
connection-mode change, and the first keystroke after an idle gap (> ~20 s).


### Update 2026-12-17: no red flash on restore (E10)

The restore sequence needs a real mode change before `07(24)`. Using the
static effect for that step briefly showed red (colour index 0) on every
restore. Single-key breathing (mode 11) works as the wake step as well and
starts with every LED off, so the colours appear without a flash. Sequence
from 0.1.1: `07(mode 11)` → 50 ms → `07(24)` → `0B` → `F6`–`FB`.
