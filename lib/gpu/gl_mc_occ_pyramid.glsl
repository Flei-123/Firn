#version 430 core
// SPDX-License-Identifier: MPL-2.0
// lib/gpu/gl_mc_occ_pyramid.glsl -- one level of the max-depth pyramid of lib/gpu/gl_mc_occ.fi. All levels live in one
// buffer; level 0 is half the frame size (rounded up), every further level half of the one before.
layout(local_size_x = 8, local_size_y = 8) in;

layout(std430, binding = 0) buffer Pyramid { float z[]; };

uniform sampler2D u_depth;
uniform ivec4 u_dst; // offset in z, width, height, unused
uniform ivec4 u_src; // offset in z, width, height, 1 = read u_depth instead of z

float src(ivec2 p) {
    p = min(p, u_src.yz - 1);
    if (u_src.w != 0) return texelFetch(u_depth, p, 0).r;
    return z[u_src.x + p.y * u_src.y + p.x];
}

void main() {
    ivec2 p = ivec2(gl_GlobalInvocationID.xy);
    if (p.x >= u_dst.y || p.y >= u_dst.z) return;
    ivec2 a = p * 2;
    // the farthest of the four: a box is hidden only when it lies behind every pixel it covers
    float m = max(max(src(a), src(a + ivec2(1, 0))), max(src(a + ivec2(0, 1)), src(a + ivec2(1, 1))));
    z[u_dst.x + p.y * u_dst.y + p.x] = m;
}
