# Test fonts

Two faces, made from DejaVu Sans, for the tests that need a font with a known,
tiny glyph set. A test that asks "does the fallback answer for `Ω`?" must not
depend on whichever fonts the machine running it happens to have.

| File | Made from | Keeps |
|---|---|---|
| `one-letter.ttf` | `DejaVuSans.ttf` | `A` and `.notdef` |
| `one-omega.ttf` | `DejaVuSans.ttf` | `Ω` and `.notdef` |

Both were made with `pyftsubset`:

```sh
pyftsubset DejaVuSans.ttf --text="A" --output-file=one-letter.ttf
pyftsubset DejaVuSans.ttf --text="Ω" --output-file=one-omega.ttf
```

DejaVu's licence (a permissive Bitstream Vera derivative) allows this
redistribution; the subset keeps the original licence tables.
