"""Read-only: listen on every vendor-defined input collection of the dongle /
keyboard (usage page >= 0xFF00) and the keyboard collections, printing
reports with timestamps. Usage: listen_all.py SECONDS"""
import sys, time, threading, hid

T = float(sys.argv[1]); t0 = time.time(); lock = threading.Lock()


def run(d):
    h = hid.device()
    try:
        h.open_path(d["path"])
    except OSError as e:
        with lock: print(f"skip MI_{d['interface_number']:02d} UP={d['usage_page']:04X}: {e}"); return
    tag = f"MI_{d['interface_number']:02d}/{d['usage_page']:04X}:{d['usage']:02X}"
    while time.time() - t0 < T:
        r = h.read(64, 100)
        if r:
            with lock: print(f"{time.time()-t0:6.2f}s {tag} {' '.join(f'{x:02X}' for x in r[:16])}", flush=True)
    h.close()


ths = [threading.Thread(target=run, args=(d,)) for d in hid.enumerate(0x1A2C, 0) if d["usage_page"] >= 0xFF00]
for t in ths: t.start()
for t in ths: t.join()
