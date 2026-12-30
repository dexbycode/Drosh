precision mediump float;

uniform vec4 uColor;
// One when the cursor is drawn as an outline rather than a filled box.
uniform highp float uHollow;
// The cursor's rectangle in cells, so the outline knows where its edges are. The
// vertex stage declares it too, so both say highp.
uniform highp vec4 uRect;
// The frame's thickness, in cell units.
//
// The thickness is a real width on the screen, so it is worked out where the
// cell's size is known — here the uniform would be the *fragment* stage's own,
// which is not the one the vertex stage sets.
uniform highp vec2 uEdge;

in highp vec2 vLocal;

out vec4 fragColor;

void main() {
    if (uHollow > 0.5) {
        // The hollow cursor is a frame: the middle is the terminal's own
        // colours, so the text under it stays readable and the cursor still
        // says where it is.
        //
        // At least a pixel and a half on the screen, and never more than a
        // quarter of the cell — a frame measured only in cell fractions is
        // invisible on a small cell and a slab on a large one.
        vec2 edge = uEdge;
        float left = vLocal.x;
        float right = uRect.z - vLocal.x;
        float top = vLocal.y;
        float bottom = uRect.w - vLocal.y;
        vec2 border = vec2(min(left, right), min(top, bottom));
        if (border.x > edge.x && border.y > edge.y) discard;
    }
    fragColor = uColor;
}
