import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

FIRST = "U+20-7E,U+A0,U+A3,U+A9,U+B7,U+D7,U+2013,U+2014,U+2018,U+2019,U+201C,U+201D,U+2022,U+2026,U+20AC,U+2318"
MORE = "U+A1-A2,U+A4-A8,U+AA-B6,U+B8-D6,U+D8-17F,U+192,U+218-21B,U+2BB-2BC,U+2C6-2C7,U+2D8-2DD,U+1E80-1E85,U+1E9E,U+1EA0-1EF9,U+2010-2012,U+2015,U+201A,U+201E,U+2020-2021,U+2030,U+2032-2033,U+2039-203A,U+2044,U+20A6,U+20A9,U+20AB,U+20B9,U+2122,U+2190-2193,U+2212,U+2215,U+21E7,U+23CE,U+2303,U+2325"
KEEP_FIRST = ["kern", "tnum"]
KEEP = ["kern", "mark", "mkmk", "ccmp", "locl", "tnum"]


def points(text):
  return [n for part in text.split(",") for a, _, b in [part[2:].partition("-")] for n in range(int(a, 16), int(b or a, 16) + 1)]


def flatten_kern(font):
  if "GPOS" not in font:
    return
  for lk in font["GPOS"].table.LookupList.Lookup:
    if lk.LookupType != 2:
      continue
    for st in lk.SubTable:
      st.ValueFormat1 &= ~0x0040
      st.ValueFormat2 &= ~0x0040
      if st.Format == 2:
        for r1 in st.Class1Record:
          for r2 in r1.Class2Record:
            for val in (r2.Value1, r2.Value2):
              if hasattr(val, "XAdvDevice"):
                del val.XAdvDevice
      elif st.Format == 1:
        for ps in st.PairSet:
          for pvr in ps.PairValueRecord:
            for val in (pvr.Value1, pvr.Value2):
              if hasattr(val, "XAdvDevice"):
                del val.XAdvDevice


def cut(source, limits, wanted, to, features=KEEP):
  font = TTFont(source)
  font = instancer.instantiateVariableFont(font, limits) if limits else font
  flatten_kern(font)
  options = subset.Options()
  options.layout_features = features
  options.hinting = False
  options.flavor = "woff2"
  options.name_IDs = [0, 1, 2, 13, 14]
  options.drop_tables += ["STAT", "gasp"]
  s = subset.Subsetter(options)
  s.populate(unicodes=points(wanted))
  s.subset(font)
  font.flavor = "woff2"
  font.save(to)
  return font


COMMON = " etaoinshrdlucmfwypvbgkETAOINS0123456789"


def width(font):
  m, c = font["hmtx"], font.getBestCmap()
  return sum(m[c[ord(x)]][0] for x in COMMON) / len(COMMON) / font["head"].unitsPerEm


if __name__ == "__main__":
  if len(sys.argv) < 4:
    sys.exit("usage: cut-font.py <font> <name> <folder> [axis=value ...]")
  source, name, folder = sys.argv[1:4]
  limits = {k: (tuple(float(x) for x in v.split(":")) if ":" in v else float(v)) for k, _, v in (a.partition("=") for a in sys.argv[4:])}
  out = Path(folder)
  out.mkdir(parents=True, exist_ok=True)
  css = ""
  weight = limits.get("wght", 400)
  weight = " ".join(f"{x:g}" for x in weight) if isinstance(weight, tuple) else f"{weight:g}"
  family = TTFont(source)["name"].getDebugName(16) or TTFont(source)["name"].getDebugName(1)
  family = family.replace(" Variable", "")
  for part, wanted, features in (("", FIRST, KEEP_FIRST), ("-more", MORE, KEEP)):
    to = out / f"{name}{part}.woff2"
    font = cut(source, limits, wanted, to, features)
    have = font.getBestCmap()
    print(f"{to}: {to.stat().st_size} bytes, {len(have)} characters", file=sys.stderr)
    css += f'@font-face {{\n  font-family: "{family}";\n  src: url("/assets/{to.name}") format("woff2");\n  font-weight: {weight};\n  font-display: swap;\n  unicode-range: {wanted.replace(",", ", ")};\n}}\n'
    if not part:
      first = font
  arial = next(
    (
      p
      for p in ("/System/Library/Fonts/Supplemental/Arial.ttf", "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf")
      if Path(p).exists()
    ),
    None,
  )
  if arial:
    scale = width(first) / width(TTFont(arial))
    em = first["head"].unitsPerEm
    h = first["hhea"]

    def pc(n):
      return f"{100 * n / em / scale:.1f}%"

    css += f'@font-face {{\n  font-family: "{family} Fallback";\n  src: local("Arial"), local("Liberation Sans");\n  size-adjust: {100 * scale:.1f}%;\n  ascent-override: {pc(h.ascent)};\n  descent-override: {pc(-h.descent)};\n  line-gap-override: {pc(h.lineGap)};\n}}\n'
  print(css)
