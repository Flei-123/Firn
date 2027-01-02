#version 430 core
// SPDX-License-Identifier: MPL-2.0
// lib/gpu/gl_mc_cull.glsl -- writes the indirect commands of every section of lib/gpu/gl_mc_cull.fi: nothing for a
// section outside the view, else the stretches of face buckets the camera can see (lib/mc/draw/draw_section.fi picks
// the same ones on the CPU).
layout(local_size_x = 64) in;

struct Cmd { uint count, instances, first, base_vertex, base_instance; };

// only uint words: std430 packs it like draw_section.SecRec
struct Sec { uint slot, cmd_at, ncmd, bucketed, first, base_vertex, count; uint ends[7]; };

layout(std430, binding = 0) readonly buffer Sections { Sec sec[]; };
layout(std430, binding = 1) readonly buffer Origins { vec4 origin[]; };  // section origin - anchor, per mesh slot
layout(std430, binding = 2) writeonly buffer Commands { Cmd cmds[]; };

uniform mat4 u_rv;  // the matrix of the voxel pass
uniform vec3 u_rel; // anchor - camera
uniform int u_count; // sections

// Models may reach out of their section (fences, signs): the box is one block larger on every side.
const float BOX_LO = -1.0;
const float BOX_HI = 17.0;

// A box is outside only when all corners are beyond the same clip plane, so a visible one is never dropped.
bool in_view(vec3 base) {
    uint outside = 63u;
    for (int i = 0; i < 8; i++) {
        vec3 corner = vec3((i & 1) != 0 ? BOX_HI : BOX_LO, (i & 2) != 0 ? BOX_HI : BOX_LO, (i & 4) != 0 ? BOX_HI : BOX_LO);
        vec4 c = u_rv * vec4(base + corner, 1.0);
        uint bits = 0u;
        if (c.x < -c.w) bits |= 1u;
        if (c.x > c.w) bits |= 2u;
        if (c.y < -c.w) bits |= 4u;
        if (c.y > c.w) bits |= 8u;
        if (c.z < -c.w) bits |= 16u;
        if (c.z > c.w) bits |= 32u;
        outside &= bits;
    }
    return outside == 0u;
}

// Bucket k: faces -x +x -y +y -z +z, other (draw_faces.face_visible, conservative by 1/100 block).
bool faces_camera(int k, vec3 r) {
    if (k == 6) return true;
    float v = r[k >> 1];
    return (k & 1) == 0 ? v + 16.0 > -0.01 : v < 0.01;
}

uint slots_used;

void put(Sec s, uint count, uint first) {
    cmds[s.cmd_at + slots_used] = Cmd(count, 1u, first, s.base_vertex, 0u);
    slots_used++;
}

void put_buckets(Sec s, vec3 r) {
    uint start = 0u, end = 0u, prev = 0u; // the open range [start, end) of visible buckets
    for (int k = 0; k <= 7; k++) {
        uint be = prev;
        bool vis = false;
        if (k < 7) {
            be = s.ends[k];
            vis = be > prev && faces_camera(k, r);
        }
        if (vis && end == prev && end > start) {
            end = be;
        } else if (vis || k == 7) {
            if (end > start) put(s, end - start, s.first + start);
            if (vis) {
                start = prev;
                end = be;
            }
        }
        prev = be;
    }
}

void main() {
    uint i = gl_GlobalInvocationID.x;
    if (i >= uint(u_count)) return;
    Sec s = sec[i];
    vec3 r = origin[s.slot].xyz + u_rel;
    slots_used = 0u;
    if (in_view(r)) {
        if (s.bucketed != 0u) put_buckets(s, r);
        else put(s, s.count, s.first);
    }
    while (slots_used < s.ncmd) {
        cmds[s.cmd_at + slots_used] = Cmd(0u, 0u, 0u, 0u, 0u);
        slots_used++;
    }
}
