precision mediump float;

uniform sampler2D uTexture;

in vec2 vUv;

out vec4 fragColor;

void main() {
    fragColor = texture(uTexture, vUv);
}
