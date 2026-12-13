precision mediump float;

// Single-channel coverage from the atlas, tinted by the cell's colour.
//
// The atlas is `GL_R8`: one byte per texel, the glyph's alpha. Storing colour in
// the atlas would multiply the memory by four and force a re-rasterisation for
// every colour a program chose.

// The same precision the vertex stage declares them with.
in highp vec2 vTexCoord;
in highp vec4 vColor;
in highp float vBlink;

uniform sampler2D uAtlas;
// How much of its colour a blinking glyph keeps this frame.
uniform float uBlinkAlpha;

out vec4 fragColor;

void main() {
    float coverage = texture(uAtlas, vTexCoord).r;
    float blink = mix(1.0, uBlinkAlpha, vBlink);
    fragColor = vec4(vColor.rgb, vColor.a * coverage * blink);
}
