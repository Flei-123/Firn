#version 450
#extension GL_GOOGLE_include_directive : require
// SPDX-License-Identifier: MPL-2.0
// lib/gpu/vk_glsl/quad_fs.glsl -- Vulkan port of lib/gpu/gl_quad_fs.glsl: exact sheet texel, cut-out or blend, then fog.
// Differences to GL: uniforms in the Frame UBO, the sheet is layer 0 of the array at binding 1 (the set layout of the atlas),
// the blend pass is the specialised u_trans.
#include "vk_frame.glsl"
layout(set = 0, binding = 1) uniform sampler2DArray u_sheet;
layout(location = 0) in vec2 v_uv;
layout(location = 1) flat in ivec4 v_rgba;
layout(location = 2) flat in int v_fogless;
layout(location = 3) in float v_depth;
layout(location = 0) out vec4 o_color;
void main() {
    ivec2 size = textureSize(u_sheet, 0).xy;
    ivec4 t = ivec4(texelFetch(u_sheet, ivec3(clamp(ivec2(floor(v_uv)), ivec2(0), size - 1), 0), 0) * 255.0 + 0.5);
    int alpha = t.a * v_rgba.a / 255;
    if (alpha < (u_trans == 1 ? 1 : 128)) discard;
    ivec3 c = (t.rgb * (v_rgba.rgb + 1)) >> 8;
    if (u_fog.x > 0.5 && v_fogless == 0) {
        float tt = clamp((v_depth - u_fog.y) / (u_fog.z - u_fog.y), 0.0, 1.0);
        int f = int(floor(tt * 256.0));
        c = (c * (256 - f) + ivec3(u_fogc) * f) >> 8;
    }
    o_color = vec4(vec3(c), float(u_trans == 1 ? alpha : 255)) / 255.0;
}
