// A rectangle in cell units, for the bar and underline cursors.
//
// `uRect` is `(x, y, width, height)` where one unit is one cell. The four corners
// come from `gl_VertexID`, so there is no vertex buffer: this shader draws
// exactly one quad and that is all it is for.
uniform vec4 uProjection;
uniform vec2 uCellSize;
uniform highp vec4 uRect;

// Where the fragment sits inside the cursor's rectangle, in cells.
out highp vec2 vLocal;

void main() {
    int id = gl_VertexID;
    vec2 corner = vec2(
        float(id == 1 || id == 3),
        float(id == 2 || id == 3)
    );
    vec2 cell = (uRect.xy + corner * uRect.zw) * uCellSize;
    vLocal = corner * uRect.zw;
    gl_Position = vec4(
        uProjection.xy + uProjection.zw * cell,
        0.0,
        1.0
    );
}
