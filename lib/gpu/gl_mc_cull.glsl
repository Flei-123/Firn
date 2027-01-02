#version 430 core
// SPDX-License-Identifier: MPL-2.0
// lib/gpu/gl_mc_cull.glsl -- writes the indirect commands of the sections of lib/gpu/gl_mc_cull.fi, packed per run so
// that the GPU never steps over empty commands.
//   u_mode 0: every section in the view.
//   u_mode 1: those that were visible in the previous frame (no depth needed).
//   u_mode 2: test every section against the depth of pass 1, draw the visible ones it left out, remember the result.
// The face bucket stretches repeat lib/mc/draw/draw_section.fi, which picks the same ones on the CPU.
// One workgroup never mixes runs (gl_mc_cull pads them) and packs what it draws into its own stretch of the command
// buffer, keeping the order of the list: equal depths then resolve exactly as on the CPU path, frame after frame.
layout(local_size_x = 256) in;

const uint GROUP = 256u;
const uint GROUP_CMDS = GROUP * 4u; // draw_section.GPU_VOXEL_CMDS per section

struct Cmd { uint count, instances, first, base_vertex, base_instance; };

// only uint words: std430 packs it like draw_section.SecRec
// bucketed 2 = padding, nothing to draw
struct Sec { uint slot, run, bucketed, first, base_vertex, count; uint ends[7]; };

layout(std430, binding = 0) readonly buffer Sections { Sec sec[]; };
layout(std430, binding = 1) readonly buffer Origins { vec4 origin[]; };  // section origin - anchor, per mesh slot
layout(std430, binding = 2) writeonly buffer Commands { Cmd cmds[]; };
layout(std430, binding = 3) writeonly buffer Counts { uint counts[]; };   // commands written per workgroup
layout(std430, binding = 4) readonly buffer Pyramid { float z[]; };
layout(std430, binding = 5) buffer Seen { uint seen[]; };                 // per mesh slot: last frame it was visible

uniform mat4 u_rv;      // the matrix of the voxel pass
uniform vec3 u_rel;     // anchor - camera
uniform ivec4 u_screen; // frame width, height, pyramid levels, unused
uniform ivec4 u_pass;   // mode, frame number, command offset, counter offset

shared uint made[GROUP]; // commands of each section of this workgroup

// Models may reach out of their section (fences, signs): the box is one block larger on every side.
const float BOX_LO = -1.0;
const float BOX_HI = 17.0;
const float NEAR_W = 0.1;
const float DEPTH_SLACK = 0.000001; // float rounding against the 24 bit depth buffer

vec4 corner(vec3 base, int i) {
    vec3 at = vec3((i & 1) != 0 ? BOX_HI : BOX_LO, (i & 2) != 0 ? BOX_HI : BOX_LO, (i & 4) != 0 ? BOX_HI : BOX_LO);
    return u_rv * vec4(base + at, 1.0);
}

// A box is outside only when all corners are beyond the same clip plane, so a visible one is never dropped.
bool in_view(vec3 base) {
    uint outside = 63u;
    for (int i = 0; i < 8; i++) {
        vec4 c = corner(base, i);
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

bool unoccluded(vec3 base) {
    vec2 lo = vec2(1.0e9);
    vec2 hi = vec2(-1.0e9);
    float zmin = 1.0;
    for (int i = 0; i < 8; i++) {
        vec4 c = corner(base, i);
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

// Bucket k: faces -x +x -y +y -z +z, other (draw_faces.face_visible, conservative by 1/100 block).
bool faces_camera(int k, vec3 r) {
    if (k == 6) return true;
    float v = r[k >> 1];
    return (k & 1) == 0 ? v + 16.0 > -0.01 : v < 0.01;
}

uvec2 stretch[4]; // first index, index count
uint stretches;

void add_buckets(Sec s, vec3 r) {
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
            if (end > start) stretch[stretches++] = uvec2(s.first + start, end - start);
            if (vis) {
                start = prev;
                end = be;
            }
        }
        prev = be;
    }
}

// Is the section to be drawn in this pass?
bool wanted(Sec s, vec3 r) {
    if (!in_view(r)) return false;
    uint frame = uint(u_pass.y);
    if (u_pass.x == 0) return true;
    bool drawn_first = seen[s.slot] == frame - 1u;
    if (u_pass.x == 1) return drawn_first;
    if (!unoccluded(r)) return false;
    seen[s.slot] = frame;
    return !drawn_first;
}

void main() {
    uint local = gl_LocalInvocationID.x;
    uint group = gl_WorkGroupID.x;
    Sec s = sec[gl_GlobalInvocationID.x];
    stretches = 0u;
    if (s.bucketed != 2u) {
        vec3 r = origin[s.slot].xyz + u_rel;
        if (wanted(s, r)) {
            if (s.bucketed != 0u) add_buckets(s, r);
            else stretch[stretches++] = uvec2(s.first, s.count);
        }
    }
    made[local] = stretches;
    barrier();
    uint before = 0u;
    for (uint k = 0u; k < local; k++) before += made[k];
    uint at = uint(u_pass.z) + group * GROUP_CMDS + before;
    for (uint k = 0u; k < stretches; k++) cmds[at + k] = Cmd(stretch[k].y, 1u, stretch[k].x, s.base_vertex, 0u);
    if (local == GROUP - 1u) counts[uint(u_pass.w) + group] = before + stretches;
}
