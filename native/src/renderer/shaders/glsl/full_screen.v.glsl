// A full-screen triangle, with no vertex attributes.
//
// Ghostty's background pass uses the same trick: three vertices that cover the
// viewport, so the clear is a draw like any other and the colour comes from a
// uniform instead of `glClearColor`. A triangle rather than a quad because it is
// one primitive and the rasteriser clips the overflow for free.
void main() {
    vec2 corner = vec2(
        gl_VertexID == 1 ? 3.0 : -1.0,
        gl_VertexID == 2 ? 3.0 : -1.0
    );
    gl_Position = vec4(corner, 0.0, 1.0);
}
