// The pictures a program drew.
//
// A picture is a rectangle in the surface's own pixels — the program put it at a
// cell and an offset — and a rectangle of the picture to show. The source is
// normalized on the CPU, so the shader needs nothing but the texture.
layout(location = 0) in vec4 aRect;
layout(location = 1) in vec4 aSource;

uniform vec4 uProjection;

out vec2 vUv;

void main() {
    vec2 corner = vec2(
        float(gl_VertexID == 1 || gl_VertexID == 3),
        float(gl_VertexID == 2 || gl_VertexID == 3)
    );
    vec2 pixel = aRect.xy + corner * aRect.zw;
    gl_Position = vec4(
        uProjection.xy + uProjection.zw * pixel,
        0.0,
        1.0
    );
    vUv = aSource.xy + corner * aSource.zw;
}
