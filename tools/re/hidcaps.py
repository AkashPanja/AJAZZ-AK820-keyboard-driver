"""Read-only: print HIDP_CAPS for every VID 1A2C collection. Opens each
interface with zero access (no reads/writes reach the device)."""
import ctypes, ctypes.wintypes as wt, hid

k32, hiddll = ctypes.windll.kernel32, ctypes.windll.hid
k32.CreateFileW.restype = wt.HANDLE

class CAPS(ctypes.Structure):
    _fields_ = [("Usage", ctypes.c_ushort), ("UsagePage", ctypes.c_ushort),
                ("InputReportByteLength", ctypes.c_ushort), ("OutputReportByteLength", ctypes.c_ushort),
                ("FeatureReportByteLength", ctypes.c_ushort), ("Reserved", ctypes.c_ushort * 17),
                ("NumberLinkCollectionNodes", ctypes.c_ushort), ("NumberInputButtonCaps", ctypes.c_ushort),
                ("NumberInputValueCaps", ctypes.c_ushort), ("NumberInputDataIndices", ctypes.c_ushort),
                ("NumberOutputButtonCaps", ctypes.c_ushort), ("NumberOutputValueCaps", ctypes.c_ushort),
                ("NumberOutputDataIndices", ctypes.c_ushort), ("NumberFeatureButtonCaps", ctypes.c_ushort),
                ("NumberFeatureValueCaps", ctypes.c_ushort), ("NumberFeatureDataIndices", ctypes.c_ushort)]

class VCAPS(ctypes.Structure):  # HIDP_VALUE_CAPS (we only need ReportID)
    _fields_ = [("UsagePage", ctypes.c_ushort), ("ReportID", ctypes.c_ubyte), ("_rest", ctypes.c_ubyte * 69)]

for d in hid.enumerate(0x1A2C, 0):
    p = d["path"].decode()
    h = k32.CreateFileW(p, 0, 3, None, 3, 0, None)
    if h in (None, wt.HANDLE(-1).value):
        print("open failed", p); continue
    pp = ctypes.c_void_p()
    if hiddll.HidD_GetPreparsedData(h, ctypes.byref(pp)):
        c = CAPS(); hiddll.HidP_GetCaps(pp, ctypes.byref(c))
        ids = {}
        for kind, n in ((0, c.NumberInputValueCaps), (1, c.NumberOutputValueCaps), (2, c.NumberFeatureValueCaps)):
            if n:
                arr = (VCAPS * n)(); ln = ctypes.c_ushort(n)
                hiddll.HidP_GetValueCaps(kind, arr, ctypes.byref(ln), pp)
                ids["IOF"[kind]] = sorted({a.ReportID for a in arr})
        print(f"PID={d['product_id']:04X} MI_{d['interface_number']:02d} UP=0x{c.UsagePage:04X} U=0x{c.Usage:04X} "
              f"in={c.InputReportByteLength} out={c.OutputReportByteLength} feat={c.FeatureReportByteLength} reportIDs={ids}")
        hiddll.HidD_FreePreparsedData(pp)
    k32.CloseHandle(h)
