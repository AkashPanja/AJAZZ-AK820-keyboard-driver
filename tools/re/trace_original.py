"""Launch the installed original driver under Frida and log every 65-byte
HID report it writes (WriteFile) or reads (ReadFile completion is not hooked;
writes are what matter). Read-only instrumentation: the driver behaves as
normal. Output: work/trace_original.log  (Ctrl+C / kill to stop)."""
import frida, sys, time, datetime

EXE = r"C:\Program Files\AJAZZ AK820 Max Plus三模RGB版\DeviceDriver.exe"
LOG = r"D:\Claude Code\AJAZZ Keyboard\work\trace_original.log"
JS = r"""
const wf = Module.getGlobalExportByName('WriteFile');
Interceptor.attach(wf, {
  onEnter(args) {
    const n = args[2].toInt32();
    if (n === 65 || n === 64) {
      const b = new Uint8Array(args[1].readByteArray(Math.min(n, 24)));
      send({k: 'W', n: n, hex: Array.from(b).map(x => x.toString(16).padStart(2, '0')).join(' ')});
    }
  }
});
const sf = Module.findGlobalExportByName('HidD_SetFeature');
if (sf) Interceptor.attach(sf, { onEnter(a) {
  const b = new Uint8Array(a[1].readByteArray(Math.min(a[2].toInt32(), 24)));
  send({k: 'F', n: a[2].toInt32(), hex: Array.from(b).map(x => x.toString(16).padStart(2, '0')).join(' ')});
}});
"""
log = open(LOG, "a", encoding="utf-8", buffering=1)
t0 = time.time()
def on_msg(m, _):
    if m["type"] == "send":
        p = m["payload"]
        line = f"{time.time()-t0:8.3f} {p['k']} {p['n']} {p['hex']}"
    else:
        line = f"ERR {m}"
    log.write(line + "\n"); print(line, flush=True)

pid = frida.spawn([EXE])
s = frida.attach(pid)
sc = s.create_script(JS); sc.on("message", on_msg); sc.load()
frida.resume(pid)
log.write(f"# started {datetime.datetime.now()} pid {pid}\n")
print("tracing pid", pid, flush=True)
try:
    while True:
        time.sleep(1)
except KeyboardInterrupt:
    pass
