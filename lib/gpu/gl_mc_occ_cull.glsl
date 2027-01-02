#version 430 core
// SPDX-License-Identifier: MPL-2.0
// lib/gpu/gl_mc_occ_cull.glsl -- writes the indirect commands of the two draw passes of lib/gpu/gl_mc_occ.fi.
//   u_mode 0: draw what was visible in the previous frame (no depth needed).
//   u_mode 1: test every section against the depth of pass 0, draw the visible ones pass 0 left out, remember the result.
layout(local_size_x = 64) in;

struct Cmd { uint count, instances, first, base_vertex, base_instance; };

layout(std430, binding = 0) readonly buffer Pyramid { float z[]; };
layout(std430, binding = 1) readonly buffer Origins { vec4 origin[]; };  // section origin - anchor, per mesh slot
layout(std430, binding = 2) readonly buffer Slots { uint slot_of[]; };   // per command
layout(std430, binding = 3) readonly buffer Source { Cmd src[]; };
layout(std430, binding = 4) buffer First { Cmd first_pass[]; };
layout(std430, binding = 5) buffer Second { Cmd second_pass[]; };
layout(std430, binding = 6) buffer Seen { uint seen[]; };                // per mesh slot: last frame it was visible

uniform mat4 u_rv;       // the matrix of the voxel pass
uniform vec3 u_rel;      // anchor - camera
uniform ivec4 u_screen;  // frame width, height, pyramid levels, command count
uniform ivec4 u_pass;    // mode, frame number, unused, unused

// Models may reach out of their section (fences, signs): the box is one block larger on every side.
const float BOX_LO = -1.0;
const float BOX_HI = 17.0;
const float NEAR_W = 0.1;
const float DEPTH_SLACK = 0.000001; // float rounding against the 24 bit depth buffer

bool visible(uint slot) {
    vec3 base = origin[slot].xyz + u_rel;
    vec2 lo = vec2(1.0e9);
    vec2 hi = vec2(-1.0e9);
    float zmin = 1.0;
    for (int i = 0; i < 8; i++) {
        vec3 corner = vec3((i & 1) != 0 ? BOX_HI : BOX_LO, (i & 2) != 0 ? BOX_HI : BOX_LO, (i & 4) != 0 ? BOX_HI : BOX_LO);
        vec4 c = u_rv * vec4(base + corner, 1.0);
        if (c.w <= NEAR_W) return true; // crosses the camera plane: no screen rectangle
        vec3 ndc = c.xyz / c.w;
        lo = min(lo, ndc.xy);
        hi = max(hi, ndc.xy);
        zmin = min(zmin, ndc.z * 0.5 + 0.5);
    }
    ivec2 size = u_screen.xy;
    ivec2 a = ivec2(floor((lo * 0.5 + 0.5) * vec2(size))) - 1;
    ivec2 b = ivec2(floor((hi * 0.5 + 0.5) * vec2(size))) + 1;
    if (any(lessThan(b, ivec2(0))) || any(greaterThanEqual(a, size))) return false;
    a = max(a, ivec2(0));
    b = min(b, size - 1);
    // the first level at which the rectangle spans at most 3 x 3 texels
    int level = 0;
    int offset = 0;
    ivec2 dim = (size + 1) / 2;
    while (level + 1 < u_screen.z && any(greaterThan((b >> (level + 1)) - (a >> (level + 1)), ivec2(2)))) {
        offset += dim.x * dim.y;
        dim = (dim + 1) / 2;
        level++;
    }
    ivec2 t0 = a >> (level + 1);
    ivec2 t1 = b >> (level + 1);
    float far = 0.0;
    for (int y = t0.y; y <= t1.y; y++)
        for (int x = t0.x; x <= t1.x; x++) far = max(far, z[offset + y * dim.x + x]);
    return zmin - DEPTH_SLACK <= far;
}

void main() {
    uint i = gl_GlobalInvocationID.x;
    if (i >= uint(u_screen.w)) return;
    uint slot = slot_of[i];
    uint frame = uint(u_pass.y);
    Cmd c = src[i];
    if (u_pass.x == 0) {
        if (seen[slot] != frame - 1u) c.instances = 0u;
        first_pass[i] = c;
        return;
    }
    if (c.instances != 0u) {
        if (visible(slot)) {
            seen[slot] = frame;
            if (first_pass[i].instances != 0u) c.instances = 0u;
        } else {
            c.instances = 0u;
        }
    }
    second_pass[i] = c;
}
