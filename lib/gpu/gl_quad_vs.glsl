#version 330 core
// SPDX-License-Identifier: MPL-2.0
layout(location = 0) in vec3 i_o;
layout(location = 1) in vec3 i_u;
layout(location = 2) in vec3 i_v;
layout(location = 3) in vec4 i_uv;
layout(location = 4) in vec4 i_rgba;
layout(location = 5) in float i_flags;
uniform mat4 u_rv;
uniform vec3 u_off; // retained quads: their origin relative to the camera; 0 for streamed ones
out vec2 v_uv;
flat out ivec4 v_rgba;
flat out int v_fogless;
out float v_depth;
void main() {
    int k = gl_VertexID;
    // two triangles 0-1-2, 0-2-3 of the corners (0,0) (1,0) (1,1) (0,1)
    int c = k < 3 ? k : (k == 3 ? 0 : k - 2);
    float s = (c == 1 || c == 2) ? 1.0 : 0.0;
    float t = c >= 2 ? 1.0 : 0.0;
    gl_Position = u_rv * vec4(u_off + i_o + i_u * s + i_v * t, 1.0);
    v_depth = gl_Position.w;
    v_uv = vec2(mix(i_uv.x, i_uv.z, s), mix(i_uv.y, i_uv.w, t));
    v_rgba = ivec4(i_rgba);
    v_fogless = int(i_flags) & 1;
}
