"""Summarise command builders in Ghidra pseudocode: for every function that calls
one of the HID send wrappers, print constant assignments, Sleep calls and the
wrapper call lines.  Usage: python cmdscan.py <functions_dir> <out.txt>"""
import os, re, sys

WRAP = {
    "FUN_0043f740": "FEATURE_QUERY(SetFeature 8B + 4x GetFeature 07 FB 01)",
    "FUN_0043f820": "OUT_WRITE(retry 32ms, no read)",
    "FUN_0043f900": "OUT_WRITE(retry 10ms, optional read 500ms)",
    "FUN_0043fa10": "OUT_WRITE+READ(10ms)",
    "FUN_0043f5e0": "WRAP_5e0",
    "FUN_0043f6c0": "FEATURE_SET(SetFeature 0x41)",
    "FUN_0043fb00": "WRAP_fb00", "FUN_0043fbe0": "WRAP_fbe0", "FUN_0043fce0": "WRAP_fce0",
    "FUN_0043fd60": "WRAP_fd60", "FUN_0043f110": "WRAP_f110", "FUN_0043f280": "WRAP_f280",
    "FUN_0043f350": "WRAP_f350", "FUN_0043f410": "WRAP_f410", "FUN_0043f560": "WRAP_f560",
}
interesting = re.compile(r"(=\s*(0x[0-9a-f]+|\d+|param_\d|\(\w+\)param_\d)\s*;|Sleep|" + "|".join(WRAP) + r"|memset|FUN_00405|FUN_0040b)")
d, out = sys.argv[1], sys.argv[2]
with open(out, "w", encoding="utf-8") as o:
    for fn in sorted(os.listdir(d)):
        src = open(os.path.join(d, fn), encoding="utf-8", errors="replace").read()
        called = [w for w in WRAP if w + "(" in src]
        if not called or fn[:-2] in [w[4:].lower().lstrip("0") for w in WRAP]:
            continue
        body = src[src.find("\n{") :]
        o.write(f"\n######## {fn}  -> {', '.join(WRAP[w] for w in called)}\n")
        sig = re.search(r"^\S.*\(.*\)$", src, re.M)
        o.write((sig.group(0) if sig else "") + "\n")
        for line in body.splitlines():
            if interesting.search(line) and "__security" not in line and "ExceptionList" not in line and "local_8 = 0x" not in line:
                o.write("   " + line.strip() + "\n")
print("done")
