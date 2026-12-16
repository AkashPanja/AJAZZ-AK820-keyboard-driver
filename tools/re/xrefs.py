"""Find call sites of selected imports in a PE32 and dump the enclosing code.
Usage: python xrefs.py <exe> <import1,import2,...> [context_bytes_before]
"""
import sys, pefile, capstone

path, names = sys.argv[1], sys.argv[2].split(",")
before = int(sys.argv[3],0) if len(sys.argv) > 3 else 0x60
pe = pefile.PE(path)
base = pe.OPTIONAL_HEADER.ImageBase
iat = {}
for d in pe.DIRECTORY_ENTRY_IMPORT:
    for imp in d.imports:
        if imp.name and imp.name.decode() in names:
            iat[imp.address] = imp.name.decode()
print("IAT:", {hex(k): v for k, v in iat.items()})

text = next(s for s in pe.sections if s.Name.startswith(b".text"))
code = text.get_data()
tva = base + text.VirtualAddress
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.detail = False

# call dword ptr [abs] = FF 15 xx xx xx xx ; also mov reg,[abs] (8B 35/3D/1D ..)
import struct
sites = []
for i in range(len(code) - 6):
    if code[i] == 0xFF and code[i + 1] == 0x15 or (code[i] == 0x8B and code[i + 1] in (0x35, 0x3D, 0x1D, 0x2D, 0x15, 0x0D)):
        a = struct.unpack_from("<I", code, i + 2)[0]
        if a in iat:
            sites.append((tva + i, iat[a]))
for va, n in sites:
    print(f"\n==== {n} @ {va:#x}")
    off = va - tva
    start = max(0, off - before)
    for ins in md.disasm(code[start: off + 0x20], tva + start):
        print(f"  {ins.address:#x}: {ins.mnemonic} {ins.op_str}")
