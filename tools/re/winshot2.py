"""Capture the AK820 Control window without focusing or clicking (PrintWindow)."""
import ctypes, sys
from ctypes import wintypes as wt
from PIL import Image
u = ctypes.windll.user32; g = ctypes.windll.gdi32; u.SetProcessDPIAware()
h = u.FindWindowW(None, "AK820 Control")
if not h: sys.exit("window not found")
r = wt.RECT(); u.GetWindowRect(h, ctypes.byref(r)); w, hh = r.right - r.left, r.bottom - r.top
dc = u.GetWindowDC(h); mdc = g.CreateCompatibleDC(dc); bmp = g.CreateCompatibleBitmap(dc, w, hh); g.SelectObject(mdc, bmp)
u.PrintWindow(h, mdc, 2)
class BIH(ctypes.Structure):
    _fields_ = [("biSize", wt.DWORD), ("biWidth", ctypes.c_long), ("biHeight", ctypes.c_long), ("biPlanes", wt.WORD), ("biBitCount", wt.WORD),
                ("biCompression", wt.DWORD), ("biSizeImage", wt.DWORD), ("a", ctypes.c_long), ("b", ctypes.c_long), ("c", wt.DWORD), ("d", wt.DWORD)]
bi = BIH(); bi.biSize = ctypes.sizeof(BIH); bi.biWidth = w; bi.biHeight = -hh; bi.biPlanes = 1; bi.biBitCount = 32
buf = ctypes.create_string_buffer(w * hh * 4); g.GetDIBits(mdc, bmp, 0, hh, buf, ctypes.byref(bi), 0)
Image.frombuffer("RGBA", (w, hh), buf, "raw", "BGRA", 0, 1).convert("RGB").save(sys.argv[1])
g.DeleteObject(bmp); g.DeleteDC(mdc); u.ReleaseDC(h, dc); print(w, hh)
