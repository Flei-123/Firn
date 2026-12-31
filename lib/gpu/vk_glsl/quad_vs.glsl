#version 450
#extension GL_GOOGLE_include_directive : require
// SPDX-License-Identifier: MPL-2.0
// lib/gpu/vk_glsl/quad_vs.glsl -- Vulkan port of lib/gpu/gl_quad_vs.glsl: one instance per quad record (mc.quad.quad_list), camera relative.
// Differences to GL: u_rv from the Frame UBO, interface locations, gl_VertexIndex, clip z remapped to 0..w (v_depth = w taken before).
#include "vk_frame.glsl"
layout(location = 0) in vec3 i_o;
layout(location = 1) in vec3 i_u;
layout(location = 2) in vec3 i_v;
layout(location = 3) in vec4 i_uv;
layout(location = 4) in vec4 i_rgba;
layout(location = 5) in float i_flags;
layout(location = 0) out vec2 v_uv;
layout(location = 1) flat out ivec4 v_rgba;
layout(location = 2) flat out int v_fogless;
layout(location = 3) out float v_depth;
void main() {
    int k = gl_VertexIndex;
    // two triangles 0-1-2, 0-2-3 of the corners (0,0) (1,0) (1,1) (0,1)
    int c = k < 3 ? k : (k == 3 ? 0 : k - 2);
    float s = (c == 1 || c == 2) ? 1.0 : 0.0;
    float t = c >= 2 ? 1.0 : 0.0;
    gl_Position = u_rv * vec4(i_o + i_u * s + i_v * t, 1.0);
    v_depth = gl_Position.w;
    gl_Position.z = (gl_Position.z + gl_Position.w) * 0.5;
    v_uv = vec2(mix(i_uv.x, i_uv.z, s), mix(i_uv.y, i_uv.w, t));
    v_rgba = ivec4(i_rgba);
    v_fogless = int(i_flags) & 1;
}
