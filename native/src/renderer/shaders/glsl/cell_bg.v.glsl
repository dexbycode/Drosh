// A cell's background: one instanced quad per cell, a flat colour.
//
// Every attribute comes from the 20-byte background record, so the buffer the
// CPU packs is exactly the buffer the GPU reads.
layout(location = 0) in uvec2 aGridPos;
layout(location = 1) in vec4 aColor;
layout(location = 2) in vec4 aUnderline;
layout(location = 3) in vec4 aStrikethrough;
layout(location = 4) in vec4 aOverline;

uniform vec4 uProjection;
uniform vec2 uCellSize;

// A varying that both stages declare must declare the same precision in both:
// the vertex stage's floats are highp by default and the fragment stage's are
// whatever it says, and a mismatch is a link error, not a warning.
out highp vec4 vColor;
out highp vec4 vUnderline;
out highp vec4 vStrikethrough;
out highp vec4 vOverline;

// Where the fragment sits inside its cell, in cells.
out highp vec2 vLocal;

void main() {
    vec2 corner = vec2(
        float(gl_VertexID == 1 || gl_VertexID == 3),
        float(gl_VertexID == 2 || gl_VertexID == 3)
    );

    // The grid row is signed: the frame's overscan rows sit above and below the
    // viewport, and a row above is negative.
    int gridRow = drosh_grid_row(aGridPos.y);
    vec2 cell = vec2(float(aGridPos.x), float(gridRow)) * uCellSize;

    gl_Position = vec4(
        uProjection.xy + uProjection.zw * (cell + corner * uCellSize),
        0.0,
        1.0
    );

    vColor = aColor;
    vUnderline = aUnderline;
    vStrikethrough = aStrikethrough;
    vOverline = aOverline;
    vLocal = corner;
}
