precision mediump float;

// The same precision the vertex stage declares them with.
in highp vec4 vColor;
in highp vec4 vUnderline;
in highp vec4 vStrikethrough;
in highp vec4 vOverline;
in highp vec2 vLocal;

out vec4 fragColor;

void main() {
    fragColor = vColor;

    // The decorations, if the cell has them.
    //
    // They are drawn here, in the cell's own quad, rather than as glyphs: a rule
    // belongs to the cell, not to the character in it. Each colour's alpha says
    // whether there is one at all — a cell without it carries a transparent
    // colour and nothing is drawn.
    //
    // The rule is 0.06 of the cell's height: on a small cell a thicker one would
    // start eating the text around it.
    float rule = 0.06;

    // The underline's style is packed in the alpha byte as a small integer: 1
    // single, 2 double, 3 curly, 4 dotted, 5 dashed. The same vec4 carries the
    // rule's colour in rgb.
    bool underlined = false;
    if (vUnderline.a > 0.0) {
        float style = floor(vUnderline.a * 255.0 + 0.5);
        float x = vLocal.x;
        float y = vLocal.y;
        if (style < 1.5) {
            underlined = y > 1.0 - rule;
        } else if (style < 2.5) {
            underlined = y > 1.0 - rule ||
                (y > 1.0 - 3.0 * rule && y < 1.0 - 2.0 * rule);
        } else if (style < 3.5) {
            float wave = 1.0 - 1.6 * rule + sin(x * 25.0) * rule;
            underlined = abs(y - wave) < rule * 0.5;
        } else if (style < 4.5) {
            underlined = y > 1.0 - rule && mod(x * 28.0, 2.0) < 1.0;
        } else {
            underlined = y > 1.0 - rule && mod(x * 10.0, 2.0) < 1.2;
        }
    }

    if (vOverline.a > 0.0 && vLocal.y < rule) {
        fragColor = vec4(vOverline.rgb, 1.0);
    } else if (vStrikethrough.a > 0.0 && abs(vLocal.y - 0.35) < rule * 0.5) {
        // Through the middle of the lowercase letters, which is where a
        // strikethrough reads as one rather than as an underline that happened
        // to be short.
        fragColor = vec4(vStrikethrough.rgb, 1.0);
    } else if (underlined) {
        fragColor = vec4(vUnderline.rgb, 1.0);
    }
}
