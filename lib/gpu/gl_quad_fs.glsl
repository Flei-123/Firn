#version 330 core
// SPDX-License-Identifier: MPL-2.0
uniform sampler2D u_sheet;
uniform vec4 u_fog;
uniform vec3 u_fogc;
uniform int u_blend;
in vec2 v_uv;
flat in ivec4 v_rgba;
flat in int v_fogless;
in float v_depth;
out vec4 o_color;
void main() {
    ivec2 size = textureSize(u_sheet, 0);
    ivec4 t = ivec4(texelFetch(u_sheet, clamp(ivec2(floor(v_uv)), ivec2(0), size - 1), 0) * 255.0 + 0.5);
    int alpha = t.a * v_rgba.a / 255;
    if (alpha < (u_blend == 1 ? 1 : 128)) discard;
    ivec3 c = (t.rgb * (v_rgba.rgb + 1)) >> 8;
    if (u_fog.x > 0.5 && v_fogless == 0) {
        float tt = clamp((v_depth - u_fog.y) / (u_fog.z - u_fog.y), 0.0, 1.0);
        int f = int(floor(tt * 256.0));
        c = (c * (256 - f) + ivec3(u_fogc) * f) >> 8;
    }
    o_color = vec4(vec3(c), float(u_blend == 1 ? alpha : 255)) / 255.0;
}
