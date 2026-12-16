// A glyph: one instanced quad per visible sprite.
//
// `aGlyphSize` and `aOffset` are in pixels at the size the mask was rasterised —
// they describe the glyph, not the cell. A pinch re-rasterises at the new size
// rather than scaling these: a bitmap scaled up by nearest-neighbour doubles its
// strokes, which is a blurry font rather than a large one.
layout(location = 0) in uvec2 aAtlasRect;
layout(location = 1) in uvec2 aGlyphSize;
layout(location = 2) in ivec2 aOffset;
layout(location = 3) in uvec2 aGridPos;
layout(location = 4) in vec4 aColor;
layout(location = 5) in uint aFlags;
layout(location = 6) in uint aSpan;

uniform vec4 uProjection;
uniform vec2 uCellSize;
uniform vec2 uAtlasSize;
// The colour atlas is its own texture, and smaller than the coverage one.
uniform vec2 uColourAtlasSize;
// How much larger the mask was rasterised than the font is. A small font's mask
// is rasterised at twice the size and drawn at half of it, so that a stroke one
// pixel wide survives being sampled between texels.
uniform float uAtlasScale;

// The varyings are declared by both stages, so both say highp: the vertex
// stage's floats are highp by default and the fragment stage's are mediump, and
// a mismatch is a link error.
out highp vec2 vTexCoord;
out highp vec4 vColor;
// One when the glyph is a blinking one; the fragment dims it in the dark half of
// the blink.
out highp float vBlink;
// One when the sprite is a picture: its texels are its own colours, not
// coverage to be tinted by the cell.
out highp float vColour;
// Bold and italic are synthetic when the face has no separate style file.
out highp float vBold;
out highp float vItalic;

void main() {
    vec2 corner = vec2(
        float(gl_VertexID == 1 || gl_VertexID == 3),
        float(gl_VertexID == 2 || gl_VertexID == 3)
    );

    int gridRow = drosh_grid_row(aGridPos.y);
    vec2 cell = vec2(float(aGridPos.x), float(gridRow)) * uCellSize;

    // The mask's size, in atlas texels.
    vec2 natural = vec2(aGlyphSize);

    // The size to draw it at: the font's size, not the mask's. The mask may have
    // been rasterised larger than the font, and the extra resolution is what
    // keeps a small font's strokes sharp.
    vec2 drawn = natural / uAtlasScale;

    // The offset is where the glyph sits inside its cell, in the rasterised
    // mask's pixels; it does not change when the font does, because the pen
    // position is the cell's.
    vec2 offset = vec2(aOffset) / uAtlasScale;

    // A glyph wider than the cell it owns is fitted to it. CJK, an emoji and
    // some symbols are drawn at two or three times the cell width by the font;
    // at their natural size they overlap their neighbours. The cell's width is
    // the terminal's — a column is a column — so the glyph is squeezed into it.
    // A wide character owns two columns, so its target is twice the cell.
    float targetWidth = uCellSize.x * float(max(aSpan, 1u));
    float squeeze = (drawn.x > 0.0) ? min(1.0, targetWidth / drawn.x) : 1.0;

    vec2 size = vec2(drawn.x * squeeze, drawn.y);

    // A glyph whose bearing already pushes it past the cell is moved back
    // inside it: the ink of the last column would otherwise run over the screen
    // edge and be cut there, which reads as a letter sliced down its side.
    offset.x = min(offset.x, max(0.0, targetWidth - size.x));

    // A wide glyph (CJK, a Nerd Font icon) is one glyph in two cells, and its
    // mask is narrower than the two cells it covers: the font gives it one
    // advance, not two. Drawing it from the pen would put the ink hard against
    // the left edge of the pair, so it is centred in the space it was given.
    // Narrow cells are left alone — their left bearing is the font's, and moving
    // it would shift every stroke in the grid.
    float spare = (aSpan > 1u) ? max(0.0, targetWidth - size.x) * 0.5 : 0.0;

    // Italic slants the glyph to the right at the top of the cell.
    vec2 pen = cell + offset + vec2(spare, 0.0);
    if ((aFlags & 16u) != 0u) {
        pen.x += (1.0 - corner.y) * size.y * 0.22;
    }
    gl_Position = vec4(
        uProjection.xy + uProjection.zw * (pen + corner * size),
        0.0,
        1.0
    );

    // The UV walks the *atlas* texels, which do not scale. Inset by half a texel:
    // GL_LINEAR blends the four texels around every sample, and at a rectangle's
    // edge those include the neighbouring glyph's — the faint line at the letter
    // edges.
    bool isColour = (aFlags & 4u) != 0u;
    vec2 atlasSize = isColour ? uColourAtlasSize : uAtlasSize;
    vTexCoord = (aFlags & 1u) != 0u
        ? (vec2(aAtlasRect) + 0.5) / atlasSize
        : (vec2(aAtlasRect) + 0.5 + corner * max(natural - 1.0, vec2(0.0))) / atlasSize;

    vColor = aColor;
    vBlink = float((aFlags & 2u) != 0u);
    vColour = float(isColour);
    vBold = float((aFlags & 8u) != 0u);
    vItalic = float((aFlags & 16u) != 0u);
}
