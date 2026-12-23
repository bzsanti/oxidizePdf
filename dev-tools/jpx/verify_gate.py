#!/usr/bin/env python3
"""P1 gate field re-verification for the T.803 codestreams (#950).

Walks main-header and tile-part marker segments strictly by their Lxx
lengths and prints the P1-scope features per ITU-T T.800 | ISO/IEC
15444-1 Annex A (Tables A.12-A.28), the same layout OpenJPEG 2.5.0
`opj_j2k_read_cod`/`read_SQcd_SQcc` implements:

  COD: Scod | prog | layers(2) | mct | per component:
       NL | cww | cch | cblksty | qmfbid | (PPx,PPy)*NL+1 if Scod&0x01
  Scod bits: 0x01 precinct sizes follow, 0x02 SOP markers, 0x04 EPH marker
  Sqcd bits: 7-5 guard bits, 3-0 style (0 = no quantization / 1-byte
       reversible exponents, 1 = scalar derived, 2 = expounded / 2 bytes)
  cblksty:   0x01 LAZY, 0x02 RESET, 0x04 TERM, 0x08 VSC, 0x10 PTERM,
       0x20 SEGSYM

Dev-side adjudication tool: OpenJPEG (opj_dump) stays the Tier-1 oracle;
this script only re-derives the same fields from the bytes so the gate
record in manifest.json/README.md is executable, not asserted.

Usage: python3 dev-tools/jpx/verify_gate.py [input-dir]   # default ./data/input
"""
import sys
from pathlib import Path

MARKERS = {
    0xFF4F: "SOC", 0xFF51: "SIZ", 0xFF52: "COD", 0xFF53: "COC",
    0xFF54: "WAT", 0xFF55: "TLM", 0xFF57: "PLM", 0xFF58: "PLT",
    0xFF5C: "QCD", 0xFF5D: "QCC", 0xFF5E: "RGN", 0xFF5F: "POC",
    0xFF60: "PPM", 0xFF61: "PPT", 0xFF63: "CRG", 0xFF64: "COM",
    0xFF90: "SOT", 0xFF91: "SOP", 0xFF92: "EPH", 0xFF93: "SOD",
    0xFFD9: "EOC",
}
NO_LENGTH = {0xFF4F, 0xFF91, 0xFF92, 0xFF93, 0xFFD9}
PROG = {0: "LRCP", 1: "RLCP", 2: "RPCL", 3: "PCRL", 4: "CPRL"}
QSTYLE = {0: "no-quantization", 1: "derived", 2: "expounded"}
CBS_BITS = "LAZY RESET TERM VSC PTERM SEGSYM".split()
# COD with explicit precincts is the only variable case here; SIZ drives Csiz.


def u16(b, i):
    return int.from_bytes(b[i:i + 2], "big")


def u32(b, i):
    return int.from_bytes(b[i:i + 4], "big")


def cblksty_bits(v):
    return [n for n, bit in zip(CBS_BITS, range(6)) if v >> bit & 1] or ["pure-MQ"]


def spcod(b, p, nc, precincts):
    """One SPcod/SPcoc parameter block, repeated for `nc` (COC) components.
    Layout (T.800 Table A.15): NL | xcb | ycb | cblksty | qmfbid |
    (PPx/PPy)*(NL+1) if PRT. Width/height are FULL bytes, size 2^(v+2),
    v in [0,8] and xcb+ycb <= 12. COD carries a single block applied to
    every component without a COC override."""
    comps = []
    for _ in range(nc):
        nl, xcb, ycb, sty, qmf = b[p], b[p + 1], b[p + 2], b[p + 3], b[p + 4]
        p += 5
        precs = []
        if precincts:
            for _ in range(nl + 1):
                precs.append((b[p] & 0xF, b[p] >> 4))  # (PPx, PPy)
                p += 1
        comps.append(dict(nl=nl, res=nl + 1, cbw=2 ** (xcb + 2),
                          cbh=2 ** (ycb + 2), sty=sty, qmfbid=qmf,
                          precs=precs))
    return comps, p


def parse(path):
    b = path.read_bytes()
    assert u16(b, 0) == 0xFF4F, f"{path.name}: missing SOC"
    i, csiz = 2, 0
    out = {"file": path.name}
    while i < len(b) - 1:
        if b[i] != 0xFF:
            out["error"] = f"non-marker byte {b[i]:#04x} at {i}"
            return out
        m = u16(b, i)
        if m == 0xFF93:  # SOD: packet data begins
            return out
        if m in NO_LENGTH:
            i += 2
            continue
        ln = u16(b, i + 2)
        c = i + 4  # content after marker+Lxx
        if m == 0xFF51:
            csiz = u16(b, c + 34)
            out["SIZ"] = dict(rsiz=f"0x{u16(b, c):04x}",
                              x=u32(b, c + 2), y=u32(b, c + 6),
                              tiles=f"{u32(b, c + 18)}x{u32(b, c + 22)}",
                              csiz=csiz,
                              comps=[(b[c + 36 + 3 * k] & 0x7F,
                                      b[c + 36 + 3 * k] >> 7)
                                     for k in range(min(csiz, 4))])
        elif m in (0xFF52, 0xFF53):
            scod, prog = b[c], b[c + 1]
            layers = u16(b, c + 2)
            mct = b[c + 4]
            p = c + 5
            if m == 0xFF53:
                p = c + 1 + (1 if csiz < 257 else 2)  # Ccoc after index byte
                scod = b[p - 1]
            comps, _ = spcod(b, p, 1, scod & 1)  # one block; COD applies to all
            key = "COD" if m == 0xFF52 else f"COC{b[c]}"
            out[key] = dict(scod=f"0x{scod:02x}",
                            flags=[n for n, bit in
                                   (("PRT", 0), ("SOP", 1), ("EPH", 2))
                                   if scod >> bit & 1] or ["default"],
                            prog=PROG.get(prog, f"?{prog}"), layers=layers,
                            mct=mct, comps=comps)
        elif m in (0xFF5C, 0xFF5D):
            sq = b[c]
            style, guard = sq & 3, sq >> 5
            n_bytes = ln - 3  # segment Lxx incl. itself: [Sqcx][steps...]
            nsteps = n_bytes if style == 0 else n_bytes // 2
            out["QCD" if m == 0xFF5C else "QCC"] = dict(
                sqcd=f"0x{sq:02x}", style=QSTYLE.get(style, f"?{style}"),
                guard=guard, steps=nsteps)
        i += 2 + ln
    return out


def main():
    d = Path(sys.argv[1] if len(sys.argv) > 1 else
             Path(__file__).parent / "data/input")
    gate = ["p0_01", "p0_11", "p0_12", "p0_14", "p0_16"]
    for name in gate:
        r = parse(d / f"{name}.j2k")
        print(f"== {r.pop('file')}")
        for k, v in r.items():
            print(f"   {k}: {v}")
        cod = r.get("COD", {})
        for comp in cod.get("comps", []):
            print(f"   cblksty={comp['sty']:#04x} -> {'|'.join(cblksty_bits(comp['sty']))}")


if __name__ == "__main__":
    main()
