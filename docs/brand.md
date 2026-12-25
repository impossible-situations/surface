# Brand

How the Surface mark is drawn, how it moves, and how it sits with Allo. [book.html](brand/book.html) shows each of these at work.

## Name

- Prose writes Surface with a capital S. Crates, packages and commands write `surface`.
- The name beside the mark is text, set in Allo at weight 600.

## Mark

The mark is four tiles, and each tile is a quarter circle in a square. One tile turns while the other three hold still, as an answer [leaves out what has not changed](data.md#answers-that-leave-out-what-has-not-changed).

| Measure | `mark.svg` | `mark-small.svg` | `favicon.svg` |
| --- | --- | --- | --- |
| Shown at | 32 px and up | 24 px and below | A browser tab |
| Box | 96 | 16 | 24, in the middle of a 32 square |
| Tile | 45 | 7 | 10 |
| Gap | 6 | 2 | 4 |
| Corner radius | 6 | 1 | 1.5 |

- A unit is a sixteenth of the box. The gap and the corners of `mark.svg` are one unit each, and the gap of `mark-small.svg` is two.
- A tile that has made no turn has its square corner at the top left. At rest the tiles have made 2, 0, 0 and 2 quarter turns, clockwise from the top left.
- Clear space on each side is a quarter of the mark's width.
- Straight edges meet the pixel grid at 32, 64 and 96 px in `mark.svg`, at 16 px in `mark-small.svg`, and at 16 and 32 px in `favicon.svg`.

## Motion

Eight turns make a loop. The last column gives the quarter turns each tile has made, clockwise from the top left.

| Step | Tile | Direction | Turns made |
| --- | --- | --- | --- |
| 1 | Bottom left | Anticlockwise | 2, 0, 0, 1 |
| 2 | Top right | Anticlockwise | 2, -1, 0, 1 |
| 3 | Top left | Clockwise | 3, -1, 0, 1 |
| 4 | Bottom right | Clockwise | 3, -1, 1, 1 |
| 5 | Top left | Anticlockwise | 2, -1, 1, 1 |
| 6 | Bottom right | Anticlockwise | 2, -1, 0, 1 |
| 7 | Bottom left | Clockwise | 2, -1, 0, 2 |
| 8 | Top right | Clockwise | 2, 0, 0, 2 |

- A turn takes 0.56 s, twice the kit's `--slow`, on the kit's `--ease`. The mark then holds for 0.94 s, and the loop takes 12 s.
- A turning tile is scaled by `1 / (|cos a| + |sin a|)`, which keeps it inside its own square.
- The loop starts halfway through a hold, so a page opens on a still mark.
- The site's home page and the head of a document may show the loop. An app shows the mark at rest.
- A reader who asks for less motion sees the mark at rest.
- `cargo surface check` does not read the durations inside an SVG. After changing `--slow` or `--ease`, change `TURN_SECONDS` and `EASE` in `scripts/tools/draw-brand.py`, draw the files again, and change the times in this section.

## Colour

| Name | Value | Contrast | Used for |
| --- | --- | --- | --- |
| Ink | `#101a26` | 17.5:1 on white | The mark on a light ground, and the ground of the favicon, the avatar and `hero-ink.svg` |
| Marker | `#b9f23c` | 13.2:1 on ink | One tile of a mark on ink |

- `mark.svg`, `mark-small.svg` and `hero.svg` take `currentColor`.
- The tile in the marker colour is the bottom left one at rest, and the turning one in `hero-ink.svg`.
- The marker's contrast on white is 1.3:1, so a mark on a light ground has one colour.

## Allo

Allo is the kit's typeface. [Typefaces](releases.md#typefaces) has the command that cuts it.

- The mark's corners match Allo's. An Allo capital at weight 600 is 1,490 units tall, and its strokes end in corners of about 90 units, which measure 5.8 at the mark's height of 96. A cut with another `ROND` needs another corner radius.
- In a line of text the mark is `0.73em` tall, the height of a capital, and stands on the baseline.
- The cut holds weights 400 to 600, and a browser draws 600 for any heavier weight.

| Use | Weight | Size | Tracking | Line height |
| --- | --- | --- | --- | --- |
| Display | 600 | `--text-display` | -0.03em | 0.98 |
| Heading | 600 | `--text-heading` | -0.02em | 1.1 |
| Lead | 400 | `--text-lead` | 0 | 1.45 |
| Body | 400 | `--text-body` | 0 | 1.5 |
| Control or label | 500 | `--text-body` | 0 | 1.5 |

The first three sizes are the site's tokens, in `apps/site/app/theme/tokens.css`.

## Misuse

- Two tiles turning at once
- The whole mark turned
- Outlined tiles
- A colour for each tile
- A gradient
- The marker colour on a light ground

## Files

`scripts/tools/draw-brand.py` draws every file in `docs/brand/` except `book-template.html`, which is the source of the book.

| File | Holds |
| --- | --- |
| `mark.svg`, `mark-small.svg` | The mark at rest |
| `hero.svg`, `hero-ink.svg` | The loop, in one colour and on ink |
| `favicon.svg` | The mark for a browser tab, on ink |
| `avatar.svg`, `avatar-512.png`, `touch-icon-180.png` | The mark on an ink square |
| `book.html` | The brand book, with Allo inside it |

```sh
python3 scripts/tools/draw-brand.py --png
```

`--png` draws the two PNGs as well, and needs `rsvg-convert`.

An SVG in an `<img>` cannot take the colour of the page. A mark that follows the text goes in an app's `icons.svg` or straight into its view.
