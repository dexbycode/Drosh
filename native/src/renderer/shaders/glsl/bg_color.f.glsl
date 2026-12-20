precision mediump float;

// The surface's own colour, for the strip the grid does not cover and for the
// clear before anything else is drawn.
uniform vec4 uColor;
out vec4 fragColor;

void main() {
    fragColor = uColor;
}
