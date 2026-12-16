"""List direct call sites of a target VA and dump N instructions before each.
Usage: python callers.py <exe> <target_va> [n_before_bytes]"""
import sys, struct, pefile, capstone

path, target = sys.argv[1], int(sys.argv[2], 0)
before = int(sys.argv[3], 0) if len(sys.argv) > 3 else 0x100
pe = pefile.PE(path)
base = pe.OPTIONAL_HEADER.ImageBase
text = next(s for s in pe.sections if s.Name.startswith(b".text"))
code = text.get_data()
tva = base + text.VirtualAddress
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
sites = []
for i in range(len(code) - 5):
    if code[i] == 0xE8:
        rel = struct.unpack_from("<i", code, i + 1)[0]
        if tva + i + 5 + rel == target:
            sites.append(tva + i)
print(f"{len(sites)} callers of {target:#x}")
for va in sites:
    print(f"\n==== call @ {va:#x}")
    off = va - tva
    s = max(0, off - before)
    # resync: decode from s, drop until aligned decode reaches va
    ins_list = list(md.disasm(code[s: off + 5], tva + s))
    for ins in ins_list:
        print(f"  {ins.address:#x}: {ins.mnemonic} {ins.op_str}")
