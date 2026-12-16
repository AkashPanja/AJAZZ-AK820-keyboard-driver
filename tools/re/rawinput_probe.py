"""Records the TIMESTAMPS of keyboard input reports coming from the AJAZZ
dongle (VID 1A2C) via Windows Raw Input. It never records which key was
pressed - only "input from AJAZZ device at time t". Purpose: find out whether
the keyboard sends a report by itself when it powers on / reconnects.
Usage: rawinput_probe.py SECONDS"""
import ctypes, ctypes.wintypes as wt, sys, time

u32 = ctypes.windll.user32; k32 = ctypes.windll.kernel32
WM_INPUT, RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEKEYBOARD, RIDI_DEVICENAME = 0xFF, 0x100, 0x10000003, 1, 0x20000007
LRESULT = ctypes.c_ssize_t
WNDPROC = ctypes.WINFUNCTYPE(LRESULT, wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM)
u32.DefWindowProcW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]; u32.DefWindowProcW.restype = LRESULT

class RAWINPUTDEVICE(ctypes.Structure):
    _fields_ = [("usUsagePage", wt.USHORT), ("usUsage", wt.USHORT), ("dwFlags", wt.DWORD), ("hwndTarget", wt.HWND)]
class RAWINPUTHEADER(ctypes.Structure):
    _fields_ = [("dwType", wt.DWORD), ("dwSize", wt.DWORD), ("hDevice", wt.HANDLE), ("wParam", wt.WPARAM)]
class WNDCLASS(ctypes.Structure):
    _fields_ = [("style", wt.UINT), ("lpfnWndProc", WNDPROC), ("cbClsExtra", ctypes.c_int), ("cbWndExtra", ctypes.c_int),
                ("hInstance", wt.HINSTANCE), ("hIcon", wt.HICON), ("hCursor", wt.HANDLE), ("hbrBackground", wt.HBRUSH),
                ("lpszMenuName", wt.LPCWSTR), ("lpszClassName", wt.LPCWSTR)]

names, t0, last = {}, time.time(), [0.0]
def devname(h):
    if h not in names:
        n = wt.UINT(0); u32.GetRawInputDeviceInfoW(h, RIDI_DEVICENAME, None, ctypes.byref(n))
        buf = ctypes.create_unicode_buffer(n.value + 1); u32.GetRawInputDeviceInfoW(h, RIDI_DEVICENAME, buf, ctypes.byref(n))
        names[h] = buf.value
    return names[h]

def proc(hwnd, msg, wp, lp):
    if msg == WM_INPUT:
        sz = wt.UINT(0); hs = ctypes.sizeof(RAWINPUTHEADER)
        u32.GetRawInputData(wt.HANDLE(lp), RID_INPUT, None, ctypes.byref(sz), hs)
        buf = ctypes.create_string_buffer(sz.value)
        u32.GetRawInputData(wt.HANDLE(lp), RID_INPUT, buf, ctypes.byref(sz), hs)
        hdr = RAWINPUTHEADER.from_buffer_copy(buf)
        name = devname(hdr.hDevice) if hdr.hDevice else "(none)"
        if True:
            now = time.time() - t0
            gap = now - last[0]; last[0] = now
            print(f"{now:7.2f}s  input from AJAZZ {(name.split("#")+["",""])[1]}  (gap {gap:6.2f}s)", flush=True)
    return u32.DefWindowProcW(hwnd, msg, wp, lp)

wp = WNDPROC(proc); wc = WNDCLASS(); wc.lpfnWndProc = wp; wc.lpszClassName = "akprobe"; wc.hInstance = k32.GetModuleHandleW(None)
u32.RegisterClassW(ctypes.byref(wc))
u32.CreateWindowExW.restype = wt.HWND
hwnd = u32.CreateWindowExW(0, "akprobe", "akprobe", 0, 0, 0, 0, 0, wt.HWND(-3), None, wc.hInstance, None)
rid = RAWINPUTDEVICE(1, 6, RIDEV_INPUTSINK, hwnd)
assert u32.RegisterRawInputDevices(ctypes.byref(rid), 1, ctypes.sizeof(rid))
print("listening (timestamps only)", flush=True)
msg = wt.MSG(); end = time.time() + float(sys.argv[1])
while time.time() < end:
    while u32.PeekMessageW(ctypes.byref(msg), None, 0, 0, 1):
        u32.TranslateMessage(ctypes.byref(msg)); u32.DispatchMessageW(ctypes.byref(msg))
    time.sleep(0.01)
