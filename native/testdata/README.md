# Test fonts

Two faces, made from DejaVu Sans, for the tests that need a font with a known,
tiny glyph set. A test that asks "does the fallback answer for `Ω`?" must not
depend on whichever fonts the machine running it happens to have.

| File | Made from | Keeps |
|---|---|---|
| `one-letter.ttf` | `DejaVuSans.ttf` | `A` and `.notdef` |
| `one-omega.ttf` | `DejaVuSans.ttf` | `Ω` and `.notdef` |
| `one-b.ttf` | `DejaVuSans.ttf` | `B` and `.notdef` |
| `one-emoji.ttf` | `NotoColorEmoji.ttf` | 😀 and `.notdef` |

Both were made with `pyftsubset`:

```sh
pyftsubset DejaVuSans.ttf --text="A" --output-file=one-letter.ttf
pyftsubset DejaVuSans.ttf --text="Ω" --output-file=one-omega.ttf
pyftsubset DejaVuSans.ttf --text="B" --output-file=one-b.ttf
pyftsubset NotoColorEmoji.ttf --text="😀" --output-file=one-emoji.ttf
```

DejaVu's licence (a permissive Bitstream Vera derivative) and Noto's (the SIL
Open Font License) both allow this redistribution; each subset keeps the
original licence tables. `one-emoji.ttf` also keeps the font's colour bitmap
table, which is the point of it: the test asks whether a face with no outlines
at all still draws.
