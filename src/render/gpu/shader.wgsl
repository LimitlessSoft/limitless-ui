// One quad per instance. The fragment shader works out how much of each
// pixel the shape covers, the same way the CPU rasterizer
// (`render/canvas.rs`) does, so both draw the same picture.
// Everything is in physical pixels; pixel centers are at +0.5.

struct Globals {
    size: vec2<f32>,
    pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
// The draw's one texture: the glyph atlas (one byte of coverage per pixel)
// for glyphs and plain shapes, else the image or mask (premultiplied RGBA).
// One texture, not two: wgpu (31) on OpenGL contexts older than 4.2 that
// offer compute shaders (NVIDIA's 3.3 context) binds every texture to unit
// 0, so a second one would read the first. (It likewise binds every
// uniform buffer to binding point 0: keep to one.)
@group(0) @binding(1) var image: texture_2d<f32>;

struct Inst {
    @location(0) rect: vec4<f32>,
    @location(1) color: vec4<f32>,
    @location(2) p: vec4<f32>,
    @location(3) q: vec4<f32>,
    @location(4) r: vec4<f32>,
    @location(5) k: vec4<u32>,
};

struct Varying {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) p: vec4<f32>,
    @location(2) q: vec4<f32>,
    @location(3) r: vec4<f32>,
    @location(4) @interpolate(flat) k: vec4<u32>,
};

const RECT: u32 = 0u;
const STROKE: u32 = 1u;
const ARC: u32 = 2u;
const LINE: u32 = 3u;
const TRIANGLE: u32 = 4u;
const IMAGE: u32 = 5u;
const MASK: u32 = 6u;
const GLYPH: u32 = 7u;
const AREA: u32 = 8u;

const TAU: f32 = 6.283185307179586;
const HALF_PI: f32 = 1.5707963267948966;
const BIG: f32 = 1e30;

@vertex
fn vs(@builtin(vertex_index) v: u32, inst: Inst) -> Varying {
    var corners = array<vec2<f32>, 6>(
        vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0),
        vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
    );
    let px = mix(inst.rect.xy, inst.rect.zw, corners[v]);
    let ndc = px / globals.size * 2.0 - 1.0;
    var out: Varying;
    out.pos = vec4(ndc.x, -ndc.y, 0.0, 1.0);
    out.color = inst.color;
    out.p = inst.p;
    out.q = inst.q;
    out.r = inst.r;
    out.k = inst.k;
    return out;
}

fn sat(x: f32) -> f32 {
    return clamp(x, 0.0, 1.0);
}

// How much of the pixel at `c` lies inside rounded rect `r` (x0, y0, x1, y1).
fn rect_cov(c: vec2<f32>, r: vec4<f32>, rad: f32) -> f32 {
    var cov = sat(min(min(c.x - r.x + 0.5, r.z - c.x + 0.5), min(c.y - r.y + 0.5, r.w - c.y + 0.5)));
    if rad > 0.0 {
        let qx = max(max(r.x + rad - c.x, c.x - (r.z - rad)), 0.0);
        let qy = max(max(r.y + rad - c.y, c.y - (r.w - rad)), 0.0);
        if qx > 0.0 && qy > 0.0 {
            cov = min(cov, sat(rad - length(vec2(qx, qy)) + 0.5));
        }
    }
    return cov;
}

// Signed distance from `c` to rounded rect `r`; negative inside.
fn sdf_rrect(c: vec2<f32>, r: vec4<f32>, rad: f32) -> f32 {
    let h = (r.zw - r.xy) / 2.0;
    let q = abs(c - (r.xy + h)) - (h - rad);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - rad;
}

fn rem_tau(x: f32) -> f32 {
    return x - TAU * floor(x / TAU);
}

// Distance from a point `d` from the center, `da` radians from a straight
// edge, to that edge's ray (inside the arc).
fn ray(d: f32, da: f32) -> f32 {
    if da >= HALF_PI {
        return BIG;
    }
    return d * sin(da);
}

fn ray_out(d: f32, da: f32) -> f32 {
    if da >= HALF_PI {
        return d;
    }
    return d * sin(da);
}

fn arc_cov(c: vec2<f32>, p: vec4<f32>, q: vec4<f32>, full: bool, caps: bool) -> f32 {
    let center = p.xy;
    let outer = p.z;
    let inner = p.w;
    let start = q.x;
    let sweep = q.y;
    let inset = q.z;
    let dv = c - center;
    let d = length(dv);
    var cov = sat(outer - d + 0.5);
    if inner > 0.0 {
        cov = min(cov, sat(d - inner + 0.5));
    }
    if !full && cov > 0.0 {
        let rel = rem_tau(atan2(dv.y, dv.x) - start);
        var sd: f32;
        if rel <= sweep {
            sd = min(ray(d, rel), ray(d, sweep - rel));
        } else {
            sd = -min(ray_out(d, rel - sweep), ray_out(d, TAU - rel));
        }
        cov = min(cov, sat(sd - inset + 0.5));
    }
    if caps {
        let mid = (outer + inner) / 2.0;
        let half = (outer - inner) / 2.0;
        let head = center + mid * vec2(cos(start), sin(start));
        let tail = center + mid * vec2(cos(start + sweep), sin(start + sweep));
        cov = max(cov, sat(half - length(c - head) + 0.5));
        cov = max(cov, sat(half - length(c - tail) + 0.5));
    }
    return cov;
}

fn line_cov(c: vec2<f32>, p: vec4<f32>, r: f32) -> f32 {
    let a = p.xy;
    let d = p.zw - a;
    let len2 = dot(d, d);
    var t = 0.0;
    if len2 > 0.0 {
        t = clamp(dot(c - a, d) / len2, 0.0, 1.0);
    }
    return sat(r - length(a + t * d - c) + 0.5);
}

// Signed distance to the edge p -> q, positive on the inside (`sign`).
fn edge(c: vec2<f32>, p: vec2<f32>, q: vec2<f32>, sign: f32) -> f32 {
    let e = q - p;
    let l = max(length(e), 1e-6);
    let n = vec2(-e.y, e.x) / l * sign;
    return dot(n, c - p);
}

fn triangle_cov(c: vec2<f32>, p: vec4<f32>, q: vec4<f32>) -> f32 {
    let a = p.xy;
    let b = p.zw;
    let cc = q.xy;
    let area2 = (b.x - a.x) * (cc.y - a.y) - (b.y - a.y) * (cc.x - a.x);
    if abs(area2) < 1e-6 {
        return 0.0;
    }
    let s = sign(area2);
    let d = min(min(edge(c, a, b, s), edge(c, b, cc, s)), edge(c, cc, a, s));
    return sat(d + 0.5);
}

// Premultiplied image texel, clamped to the edges.
fn texel(x: i32, y: i32, size: vec2<i32>) -> vec4<f32> {
    return textureLoad(image, clamp(vec2(x, y), vec2(0), size - 1), 0);
}

// Where image coordinate `v` samples: two texels and the blend between.
fn sample_at(v: f32, filtered: bool) -> vec3<f32> {
    if filtered {
        let f = v - 0.5;
        let i = floor(f);
        return vec3(i, i + 1.0, f - i);
    }
    let i = floor(v);
    return vec3(i, i, 0.0);
}

fn image_color(c: vec2<f32>, in: Varying) -> vec4<f32> {
    let d = in.p;
    let m = in.q;
    let cov = min(rect_cov(c, d, 0.0), rect_cov(c, m, in.r.x));
    if cov <= 0.0 {
        return vec4(0.0);
    }
    let size = vec2<i32>(i32(in.r.y), i32(in.r.z));
    let filtered = in.k.y == 1u;
    let nx = in.k.z;
    let ny = in.k.w;
    let scale = vec2(in.r.y / (d.z - d.x), in.r.z / (d.w - d.y));
    let px = floor(c);
    var acc = vec4(0.0);
    for (var ty = 0u; ty < ny; ty++) {
        let v = (px.y + (f32(ty) + 0.5) / f32(ny) - d.y) * scale.y;
        let sy = sample_at(v, filtered);
        for (var tx = 0u; tx < nx; tx++) {
            let u = (px.x + (f32(tx) + 0.5) / f32(nx) - d.x) * scale.x;
            let sx = sample_at(u, filtered);
            let p00 = texel(i32(sx.x), i32(sy.x), size);
            let p10 = texel(i32(sx.y), i32(sy.x), size);
            let p01 = texel(i32(sx.x), i32(sy.y), size);
            let p11 = texel(i32(sx.y), i32(sy.y), size);
            let top = mix(p00, p10, sx.z);
            let bottom = mix(p01, p11, sx.z);
            acc += mix(top, bottom, sy.z);
        }
    }
    return acc / f32(nx * ny) * cov * in.r.w;
}

// One piece of `fill_area`: the columns between two breakpoints of its
// top and bottom lines. Like the CPU: each column takes the lines' height
// at its center; coverage is exact vertically and at the area's ends.
// p: top line (xa, top at xa, xb, top at xb); q: (bottom at xa, bottom at
// xb, area x0, area x1); r: gradient from, to; color: first color;
// k: (AREA, second color as RGBA8, stop positions as two u16, opacity).
fn area_color(c: vec2<f32>, in: Varying) -> vec4<f32> {
    let x = clamp(c.x, in.p.x, in.p.z);
    let span = in.p.z - in.p.x;
    var f = 0.0;
    if span > 0.0 {
        f = (x - in.p.x) / span;
    }
    let a = mix(in.p.y, in.p.w, f);
    let b = mix(in.q.x, in.q.y, f);
    let top = min(a, b);
    let bottom = max(a, b);
    let py = floor(c.y);
    let px = floor(c.x);
    let cov = sat(min(px + 1.0, in.q.w) - max(px, in.q.z)) * sat(min(py + 1.0, bottom) - max(py, top));
    // Gradient position, then the two stops.
    let d = in.r.zw - in.r.xy;
    let len2 = dot(d, d);
    var t = 0.0;
    if len2 > 0.0 {
        t = dot(c - in.r.xy, d) / len2;
    }
    let t0 = f32(in.k.z & 0xFFFFu) / 65535.0;
    let t1 = f32(in.k.z >> 16u) / 65535.0;
    var m = 0.0;
    if t >= t1 {
        m = 1.0;
    } else if t > t0 {
        m = (t - t0) / (t1 - t0);
    }
    let color = mix(in.color, unpack4x8unorm(in.k.y), m);
    let alpha = color.a * bitcast<f32>(in.k.w) * cov;
    return vec4(color.rgb * alpha, alpha);
}

@fragment
fn fs(in: Varying) -> @location(0) vec4<f32> {
    let c = in.pos.xy;
    let kind = in.k.x;
    var cov = 0.0;
    switch kind {
        case 0u: { // RECT
            cov = rect_cov(c, in.p, in.q.x);
        }
        case 1u: { // STROKE
            let rad = in.q.x;
            let w = in.q.y;
            let i = in.p + vec4(w, w, -w, -w);
            let irad = max(rad - w, 0.0);
            var inner = 1.0;
            if i.x < i.z && i.y < i.w {
                inner = sat(0.5 + sdf_rrect(c, i, irad));
            }
            cov = min(sat(0.5 - sdf_rrect(c, in.p, rad)), inner);
        }
        case 2u: { // ARC
            cov = arc_cov(c, in.p, in.q, in.k.y == 1u, in.k.z == 1u);
        }
        case 3u: { // LINE
            cov = line_cov(c, in.p, in.q.x);
        }
        case 4u: { // TRIANGLE
            cov = triangle_cov(c, in.p, in.q);
        }
        case 5u: { // IMAGE
            return image_color(c, in);
        }
        case 6u: { // MASK: premultiplied texels, 1:1
            let t = vec2<i32>(floor(c - in.p.xy));
            return textureLoad(image, t, 0) * in.color.a;
        }
        case 7u: { // GLYPH
            let t = vec2<i32>(in.p.xy) + vec2<i32>(floor(c - in.p.zw));
            cov = textureLoad(image, t, 0).r;
        }
        case 8u: { // AREA
            return area_color(c, in);
        }
        default: {}
    }
    let a = in.color.a * cov;
    return vec4(in.color.rgb * a, a);
}
