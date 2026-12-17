"""AK820 MAX PLUS hardware experiment tool (documented commands only).

  ak.py status                         battery + link (cmd 0x0E, read-only)
  ak.py light MODE BRI SPD DIR COLOR   cmd 0x07, values as in the UI
                                       (MODE 1-24, BRI/SPD 1-5, DIR 0/1, COLOR 0-7)
  ak.py listen SECONDS                 print every input report

Every write is followed by a 500 ms read so we learn whether the keyboard
acknowledges it. Nothing else is ever sent."""
import sys, time, hid

MAGIC = [0xAA, 0x55, 0xCC, 0x33]


def open_dev():
    for d in hid.enumerate(0x1A2C, 0):
        if d["usage_page"] == 0xFF02 or (d["product_id"] == 0xA036 and d["interface_number"] == 2 and d["usage_page"] >= 0xFF00):
            h = hid.device(); h.open_path(d["path"])
            print(f"[dev] PID={d['product_id']:04X} MI_{d['interface_number']:02d} UP={d['usage_page']:04X}")
            return h
    sys.exit("keyboard command interface not found")


def hexs(b):
    return " ".join(f"{x:02X}" for x in b)


def xfer(h, payload, wait=0.5):
    while h.read(64, 5):
        pass
    pkt = [0x00] + payload + [0] * (64 - len(payload))
    n = h.write(pkt)
    print(f"-> ({n}) {hexs(payload)}")
    t0, got = time.time(), []
    while time.time() - t0 < wait:
        r = h.read(64, 50)
        if r:
            got.append(r); print(f"<- {int((time.time()-t0)*1000):4d}ms {hexs(r[:16])}")
    if not got:
        print("<- (no reply)")
    return got


def main():
    a = sys.argv[1:]
    h = open_dev()
    if a[0] == "status":
        r = xfer(h, MAGIC + [0x0E])
        for p in r:
            if p[:5] == MAGIC + [0x0E]:
                print(f"battery={p[5]}%  link={'up' if p[6] else 'down'}")
    elif a[0] == "light":
        mode, bri, spd, dr, col = map(int, a[1:6])
        assert 1 <= mode <= 24 and 1 <= bri <= 5 and 1 <= spd <= 5 and dr in (0, 1) and 0 <= col <= 7
        xfer(h, MAGIC + [0x07, mode - 1, bri - 1, spd - 1, dr, col])
    elif a[0] == "custom-restore":
        # Replays DeviceDriver.exe 0x411130 + 0x429ed0 with the user's backed-up colours.
        import sqlite3, re
        root = __file__.rsplit("tools", 1)[0]
        lay = open(root + "original/installer_contents/{app}/layouts/kb-k600t.xml", encoding="utf-8-sig").read()
        idx = {int(c, 16): int(i) for c, i in re.findall(r'code="(0x[0-9a-fA-F]+)"[^>]*key_index="(\d+)"', lay)}
        db = sqlite3.connect("file:" + root + "original/userdata_backup/original_user_data_v1.db?mode=ro", uri=True)
        m = db.execute("select brightness,speed,direction,colorindex from t_light_data where profile=1 and mode=24").fetchone()
        buf = [0] * 600
        n = 0
        for code, rgb in db.execute("select key_code,key_rgb from t_key_light_data where profile=1"):
            if code in idx:
                i = idx[code] * 3
                buf[i:i + 3] = [rgb & 0xFF, (rgb >> 8) & 0xFF, (rgb >> 16) & 0xFF]; n += 1
        print(f"{n} keys mapped; mode24 record bri/spd/dir/col = {m}")
        steps = a[1] if len(a) > 1 else "07,0B"
        if "PREDARK" in steps:  # mode change via single-key breathing (mode 11): starts with all LEDs off
            xfer(h, MAGIC + [0x07, 10, m[0] - 1, m[1] - 1, 0, 0], 0.1); time.sleep(0.05)
        elif "PRE" in steps:  # force a real mode change first (static), so 07(24) is not a no-op
            xfer(h, MAGIC + [0x07, 6, m[0] - 1, m[1] - 1, 0, 0], 0.1); time.sleep(0.05)
        if "07" in steps:
            xfer(h, MAGIC + [0x07, 23, m[0] - 1, m[1] - 1, m[2], m[3]], 0.1); time.sleep(0.01)
        if "0B" in steps:
            xfer(h, MAGIC + [0x0B], 0.1); time.sleep(0.01)
        if "09" in steps:   # as 0x429ed0 does on the first upload after app start
            xfer(h, MAGIC + [0x09], 0.5); time.sleep(0.1)
        for c in range(6):
            time.sleep(0.003)
            chunk = buf[c * 54:(c + 1) * 54]
            if h.write([0x00] + MAGIC + [0xF6 + c] + chunk + [0] * 5) != 65:
                sys.exit(f"chunk {c} write failed")
        print("6 colour chunks sent")
        if "0A" in steps:   # Save button in the original driver (traced at runtime)
            time.sleep(0.3); xfer(h, MAGIC + [0x0A], 0.3)
        xfer(h, MAGIC + [0x0E], 0.3)
    elif a[0] == "poll":
        # query status every 250 ms and log only changes (and gaps in replies)
        t0, last, last_rx = time.time(), None, time.time()
        while time.time() - t0 < float(a[1]):
            h.write([0x00] + MAGIC + [0x0E] + [0] * 59)
            t = time.time()
            while time.time() - t < 0.25:
                r = h.read(64, 50)
                if r and r[:5] == MAGIC + [0x0E]:
                    st = (r[5], r[6]); last_rx = time.time()
                    if st != last:
                        print(f"{time.time()-t0:6.2f}s battery={st[0]} link={st[1]}", flush=True); last = st
            if time.time() - last_rx > 0.6 and last != "silent":
                print(f"{time.time()-t0:6.2f}s NO REPLY", flush=True); last = "silent"
    elif a[0] == "gradient":
        # left->right hue gradient from layout key x positions; sends 09 + F6..FB only
        import re, colorsys
        root = __file__.rsplit("tools", 1)[0]
        lay = open(root + "original/installer_contents/{app}/layouts/kb-k600t.xml", encoding="utf-8-sig").read()
        keys = [(int(i), float(x)) for i, x in re.findall(r'key_index="(\d+)"[^>]*rect=\s*"\s*(\d+)', lay)]
        xs = [x for _, x in keys]; lo, hi = min(xs), max(xs)
        buf = [0] * 600
        for i, x in keys:
            r, g, b = colorsys.hsv_to_rgb(0.83 * (x - lo) / (hi - lo), 1, 1)
            buf[i * 3:i * 3 + 3] = [int(r * 255), int(g * 255), int(b * 255)]
        xfer(h, MAGIC + [0x09], 0.5); time.sleep(0.1)
        for c in range(6):
            time.sleep(0.003)
            assert h.write([0x00] + MAGIC + [0xF6 + c] + buf[c * 54:(c + 1) * 54] + [0] * 5) == 65
        print(f"09 + 6 gradient chunks sent ({len(keys)} keys)")
    elif a[0] == "listen":
        t0 = time.time()
        while time.time() - t0 < float(a[1]):
            r = h.read(64, 100)
            if r:
                print(f"<- {time.time()-t0:6.2f}s {hexs(r[:16])}")
    h.close()


main()
