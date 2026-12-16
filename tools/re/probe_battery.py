"""Hardware probe: send the read-only battery query (AA 55 CC 33 0E) exactly as
DeviceDriver.exe FUN_00410090 does, and dump every input report received.
Sends nothing else."""
import hid, time

dev = next(d for d in hid.enumerate(0x1A2C, 0) if d["usage_page"] == 0xFF02)
h = hid.device(); h.open_path(dev["path"]); h.set_nonblocking(False)
print("opened", dev["product_id"].__format__("04X"), "MI", dev["interface_number"])
# drain anything pending
while h.read(64, 20): pass
pkt = [0x00, 0xAA, 0x55, 0xCC, 0x33, 0x0E] + [0] * 59
print("write ->", h.write(pkt))
t0 = time.time()
while time.time() - t0 < 1.0:
    r = h.read(64, 200)
    if r:
        print(f"{(time.time()-t0)*1000:6.0f}ms <-", " ".join(f"{b:02X}" for b in r[:24]))
h.close()
