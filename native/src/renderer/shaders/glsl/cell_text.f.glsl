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
// One when the sprite comes from the colour atlas.
in highp float vColour;

uniform sampler2D uAtlas;
// The pictures: an emoji is drawn from here, in its own colours.
uniform sampler2D uColorAtlas;
// How much of its colour a blinking glyph keeps this frame.
uniform float uBlinkAlpha;

out vec4 fragColor;

void main() {
    float blink = mix(1.0, uBlinkAlpha, vBlink);
    if (vColour > 0.5) {
        // A picture keeps its own colour: tinting it by the cell would turn a
        // face into a shadow of itself.
        vec4 picture = texture(uColorAtlas, vTexCoord);
        fragColor = vec4(picture.rgb, picture.a * blink);
        return;
    }
    float coverage = texture(uAtlas, vTexCoord).r;
    fragColor = vec4(vColor.rgb, vColor.a * coverage * blink);
}
