"""Writes src/text/directions/data.rs from the Unicode data that Python ships.

python tools/directions.py
"""
import pathlib
import unicodedata

CLASSES = "L R AL EN ES ET AN CS NSM BN B S WS ON LRE LRO RLE RLO PDF LRI RLI FSI PDI".split()

# The classes of the characters that are not assigned yet, from DerivedBidiClass.txt. The others are L.
UNASSIGNED = [
    (0x0590, 0x05FF, "R"), (0x0600, 0x07BF, "AL"), (0x07C0, 0x085F, "R"), (0x0860, 0x08FF, "AL"),
    (0x20A0, 0x20CF, "ET"), (0xFB1D, 0xFB4F, "R"), (0xFB50, 0xFDCF, "AL"), (0xFDF0, 0xFDFF, "AL"),
    (0xFE70, 0xFEFF, "AL"), (0x10800, 0x10CFF, "R"), (0x10D00, 0x10D3F, "AL"), (0x10D40, 0x10EBF, "R"),
    (0x10EC0, 0x10EFF, "AL"), (0x10F00, 0x10F2F, "R"), (0x10F30, 0x10F6F, "AL"), (0x10F70, 0x10FFF, "R"),
    (0x1E800, 0x1EC6F, "R"), (0x1EC70, 0x1ECBF, "AL"), (0x1ECC0, 0x1ECFF, "R"), (0x1ED00, 0x1ED4F, "AL"),
    (0x1ED50, 0x1EDFF, "R"), (0x1EE00, 0x1EEFF, "AL"), (0x1EF00, 0x1EFFF, "R"),
    (0x2065, 0x2065, "BN"), (0xFFF0, 0xFFF8, "BN"), (0xE0000, 0xE0FFF, "BN"),
]


def class_of(code):
    own = unicodedata.bidirectional(chr(code))
    if own:
        return own
    if code & 0xFFFE == 0xFFFE or 0xFDD0 <= code <= 0xFDEF:
        return "BN"
    return next((name for first, last, name in UNASSIGNED if first <= code <= last), "L")


def pairs():
    """Every opening bracket with the closing one: mirrored characters of the categories Ps and Pe, side by side in
    all blocks but one."""
    odd = {0x5B: 0x5D, 0x7B: 0x7D, 0x298D: 0x2990, 0x298F: 0x298E, 0xFF3B: 0xFF3D, 0xFF5B: 0xFF5D}
    every = [c for c in range(0x110000) if unicodedata.mirrored(chr(c)) and unicodedata.category(chr(c)) in ("Ps", "Pe")]
    opening = [c for c in every if unicodedata.category(chr(c)) == "Ps"]
    found = [(c, odd.get(c, c + 1)) for c in opening]
    assert sorted(c for pair in found for c in pair) == every, "a bracket without the other one"
    return found


def rows(items, width=116):
    line, lines = "   ", []
    for item in items:
        if len(line) + len(item) + 2 > width:
            lines.append(line)
            line = "   "
        line += f" {item},"
    return "\n".join([*lines, line])


changes, last = [], None
for code in range(0x110000):
    name = class_of(code)
    if name != last:
        changes.append(f"{code << 5 | CLASSES.index(name):#x}")
        last = name
brackets = [f"({a:#x}, {b:#x})" for a, b in pairs()]
text = f"""//! Made by `tools/directions.py` from the data of Unicode {unicodedata.unidata_version}.

/// Where the class of direction changes from one character to the next: the first character of each stretch, and in
/// the lowest five bits the place of its class in [`super::Class`].
#[rustfmt::skip]
pub(super) static CLASSES: [u32; {len(changes)}] = [
{rows(changes)}
];

/// The brackets, each opening one with the one that closes it.
#[rustfmt::skip]
pub(super) static BRACKETS: [(u32, u32); {len(brackets)}] = [
{rows(brackets)}
];
"""
to = pathlib.Path(__file__).parent.parent / "src/text/directions/data.rs"
to.parent.mkdir(exist_ok=True)
to.write_text(text, encoding="utf-8", newline="\n")
print(len(changes), "stretches and", len(brackets), "brackets")
