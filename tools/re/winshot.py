"""Screenshot the AK820 Control window: winshot.py OUT.png [page-click-x page-click-y]"""
import ctypes, sys, time
from ctypes import wintypes as wt
from PIL import ImageGrab
u = ctypes.windll.user32; u.SetProcessDPIAware()
h = u.FindWindowW(None, "AK820 Control")
if not h: sys.exit("window not found")
u.ShowWindow(h, 9); u.SetForegroundWindow(h); time.sleep(0.4)
r = wt.RECT(); u.GetWindowRect(h, ctypes.byref(r))
if len(sys.argv) > 3:
    x, y = r.left + int(sys.argv[2]), r.top + int(sys.argv[3])
    u.SetCursorPos(x - 3, y); time.sleep(0.1); u.SetCursorPos(x, y); time.sleep(0.2)
    u.mouse_event(2, 0, 0, 0, 0); time.sleep(0.05); u.mouse_event(4, 0, 0, 0, 0); time.sleep(0.7)
ImageGrab.grab((r.left, r.top, r.right, r.bottom), all_screens=True).save(sys.argv[1])
print(r.right - r.left, r.bottom - r.top)
