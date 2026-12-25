import base64
import json
import math
import subprocess
import sys
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[2]
BRAND = ROOT / "docs/brand"
ALLO = ROOT / "crates/surface-kit/kit/theme/allo.woff2"

INK = "#101a26"
MARKER = "#b9f23c"
PAPER = "#ffffff"


class Drawing(NamedTuple):
    box: float
    tile: float
    gap: float
    corner: float


MARK = Drawing(box=96, tile=45, gap=6, corner=6)
SMALL = Drawing(box=16, tile=7, gap=2, corner=1)
TAB = Drawing(box=24, tile=10, gap=4, corner=1.5)

QUARTER_TURNS = [
    (2, 0, 0, 2),
    (2, 0, 0, 1),
    (2, -1, 0, 1),
    (3, -1, 0, 1),
    (3, -1, 1, 1),
    (2, -1, 1, 1),
    (2, -1, 0, 1),
    (2, -1, 0, 2),
]
REST = QUARTER_TURNS[0]
LIT = (None, None, None, MARKER)

EASE = (0.2, 0.8, 0.2, 1)
TURN_SECONDS = 0.56
HOLD_SECONDS = 0.94
FADE_SECONDS = 0.4
FRAMES_PER_TURN = 14


def number(value):
    text = f"{value:.3f}".rstrip("0").rstrip(".")
    return "0" if text == "-0" else text


def tile_path(drawing):
    size, corner = drawing.tile, drawing.corner
    straight = math.sqrt((size - corner) ** 2 - corner**2)
    outward = size / (size - corner)

    def at(x, y):
        return f"{number(x - size / 2)} {number(y - size / 2)}"

    def arc(radius, x, y):
        return f"A{number(radius)} {number(radius)} 0 0 1 {at(x, y)}"

    return "".join(
        [
            f"M{at(corner, 0)}",
            f"L{at(straight, 0)}",
            arc(corner, straight * outward, corner * outward),
            arc(size, corner * outward, straight * outward),
            arc(corner, 0, straight),
            f"L{at(0, corner)}",
            arc(corner, corner, 0),
            "Z",
        ]
    )


def centres(drawing):
    near = drawing.tile / 2
    far = drawing.box - near
    return [(near, near), (far, near), (far, far), (near, far)]


def tiles(drawing, fills=(None,) * 4):
    path = tile_path(drawing)
    drawn = []
    for (x, y), turns, fill in zip(centres(drawing), REST, fills, strict=True):
        turned = f" rotate({turns * 90})" if turns else ""
        filled = f' fill="{fill}"' if fill else ""
        drawn.append(f'<path transform="translate({number(x)} {number(y)}){turned}" d="{path}"{filled}/>')
    return "".join(drawn)


def svg(box, body, fill="currentColor"):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{box}" fill="{fill}" role="img" aria-label="Surface">{body}</svg>\n'


def eased(progress):
    x1, y1, x2, y2 = EASE

    def along(first, second, t):
        return 3 * (1 - t) ** 2 * t * first + 3 * (1 - t) * t**2 * second + t**3

    low, high = 0.0, 1.0
    for _ in range(40):
        middle = (low + high) / 2
        if along(x1, x2, middle) < progress:
            low = middle
        else:
            high = middle
    return along(y1, y2, low)


def scale_inside_square(degrees):
    angle = math.radians(degrees)
    return 1 / (abs(math.cos(angle)) + abs(math.sin(angle)))


def turned(degrees):
    return f"transform:rotate({number(degrees)}deg) scale({number(scale_inside_square(degrees))})"


def keyframes(name, frames):
    return f"@keyframes {name}{{{''.join(f'{number(percent)}%{{{style}}}' for percent, style in frames)}}}"


def hero(on_ink):
    beat = TURN_SECONDS + HOLD_SECONDS
    total = beat * len(QUARTER_TURNS)
    path = tile_path(MARK)
    styles, body = [], []
    for tile, (x, y) in enumerate(centres(MARK)):
        resting = REST[tile] * 90
        turns, colours = [(0, turned(resting))], [(0, f"fill:{PAPER}")]
        for step, before in enumerate(QUARTER_TURNS):
            after = QUARTER_TURNS[(step + 1) % len(QUARTER_TURNS)]
            start, end = before[tile] * 90, after[tile] * 90
            if start == end:
                continue
            begins = step * beat + HOLD_SECONDS / 2
            for frame in range(FRAMES_PER_TURN + 1):
                progress = frame / FRAMES_PER_TURN
                percent = (begins + progress * TURN_SECONDS) / total * 100
                turns.append((percent, turned(start + (end - start) * eased(progress))))
            ends = begins + TURN_SECONDS
            for second, colour in [(begins - 0.02, PAPER), (begins, MARKER), (ends, MARKER), (ends + FADE_SECONDS, PAPER)]:
                colours.append((second / total * 100, f"fill:{colour}"))
        turns.append((100, turned(resting)))
        colours.append((100, f"fill:{PAPER}"))
        animations = [f"turn{tile} {number(total)}s linear infinite"]
        styles.append(keyframes(f"turn{tile}", turns))
        if on_ink:
            animations.append(f"light{tile} {number(total)}s linear infinite")
            styles.append(keyframes(f"light{tile}", colours))
        styles.append(f"#tile{tile}{{{turned(resting)};animation:{','.join(animations)}}}")
        body.append(f'<g transform="translate({number(x)} {number(y)})"><path id="tile{tile}" d="{path}"/></g>')
    styles.append("@media (prefers-reduced-motion:reduce){path{animation:none!important}}")
    drawn = f"<style>{''.join(styles)}</style>"
    if not on_ink:
        return svg("0 0 96 96", drawn + "".join(body))
    ground = f'<rect x="-48" y="-48" width="192" height="192" fill="{INK}"/>'
    return svg("-48 -48 192 192", drawn + ground + "".join(body), PAPER)


def tab():
    ground = f'<rect width="32" height="32" rx="7" fill="{INK}"/>'
    return f'{ground}<g transform="translate(4 4)">{tiles(TAB, LIT)}</g>'


def avatar():
    ground = f'<rect width="192" height="192" fill="{INK}"/>'
    return svg("0 0 192 192", f'{ground}<g transform="translate(48 48)">{tiles(MARK, LIT)}</g>', PAPER)


def book():
    text = (BRAND / "book-template.html").read_text()
    values = {
        "allo": base64.b64encode(ALLO.read_bytes()).decode(),
        "tile": tile_path(MARK),
        "tile-small": tile_path(SMALL),
        "centres": json.dumps(centres(MARK)),
        "centres-small": json.dumps(centres(SMALL)),
        "quarter-turns": json.dumps(QUARTER_TURNS),
        "ease": json.dumps(EASE),
        "turn": number(TURN_SECONDS),
        "hold": number(HOLD_SECONDS),
        "fade": number(FADE_SECONDS),
        "loop": number((TURN_SECONDS + HOLD_SECONDS) * len(QUARTER_TURNS)),
        "ink": INK,
        "marker": MARKER,
        "paper": PAPER,
        "tab": tab(),
    }
    for name, value in values.items():
        text = text.replace("{{" + name + "}}", value)
    return text


if __name__ == "__main__":
    drawings = {
        "mark.svg": svg("0 0 96 96", tiles(MARK)),
        "mark-small.svg": svg("0 0 16 16", tiles(SMALL)),
        "hero.svg": hero(on_ink=False),
        "hero-ink.svg": hero(on_ink=True),
        "avatar.svg": avatar(),
        "favicon.svg": svg("0 0 32 32", tab(), PAPER),
        "book.html": book(),
    }
    for name, text in drawings.items():
        (BRAND / name).write_text(text)
        print(f"docs/brand/{name}: {len(text.encode())} bytes")
    if "--png" in sys.argv:
        for name, size in {"avatar-512.png": 512, "touch-icon-180.png": 180}.items():
            subprocess.run(["rsvg-convert", "-w", str(size), BRAND / "avatar.svg", "-o", BRAND / name], check=True)
            print(f"docs/brand/{name}")
