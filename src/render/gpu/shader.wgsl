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
// for glyphs and plain shapes, the image or mask (premultiplied RGBA), or
// the frame's data table (`DisplayList::data`: paints, polygon corners and
// pieces of strokes, four floats a row, DATA_WIDTH rows to a texture row)
// for shapes with a paint other than a solid color, polygons and strokes.
// No kind needs two.
// One texture, not two: wgpu (31) on OpenGL contexts older than 4.2 that
// offer compute shaders (NVIDIA's 3.3 context) binds every texture to unit
// 0, so a second one would read the first. (It likewise binds every
// uniform buffer to binding point 0: keep to one.)
@group(0) @binding(1) var image: texture_2d<f32>;
const DATA_WIDTH: u32 = 1024u;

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
const POLYGON: u32 = 9u;
const SHADOW: u32 = 10u;
const SIDES: u32 = 11u;
const PIECES: u32 = 12u;

const TAU: f32 = 6.283185307179586;
const HALF_PI: f32 = 1.5707963267948966;
const BIG: f32 = 1e30;
const SQRT_2: f32 = 1.4142135623730951;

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
// xb, area x0, area x1).
fn area_cov(c: vec2<f32>, in: Varying) -> f32 {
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
    return sat(min(px + 1.0, in.q.w) - max(px, in.q.z)) * sat(min(py + 1.0, bottom) - max(py, top));
}

fn row(i: u32) -> vec4<f32> {
    return textureLoad(image, vec2<i32>(i32(i % DATA_WIDTH), i32(i / DATA_WIDTH)), 0);
}

// `Stops::at`: `n` stops from row `at` on, their positions four per row,
// then one row per color (0..=255). Rounded like the CPU's 8-bit mix.
fn stops_at(at: u32, n: u32, t: f32) -> vec4<f32> {
    let colors = at + (n + 3u) / 4u;
    var pt = row(at).x;
    var pc = row(colors);
    if t <= pt {
        return pc;
    }
    for (var i = 1u; i < n; i++) {
        let ti = row(at + i / 4u)[i % 4u];
        let ci = row(colors + i);
        if t <= ti {
            var k = 1.0;
            if ti > pt {
                k = (t - pt) / (ti - pt);
            }
            return clamp(floor(pc + (ci - pc) * k + 0.5), vec4(0.0), vec4(255.0));
        }
        pt = ti;
        pc = ci;
    }
    return pc;
}

// `Paint::at` for the paint at data row `at`, at physical pixel center `c`:
// straight RGBA, 0..=1, quantized to 8 bits like the CPU's `Color`.
// Rows: see `Canvas::gpu_paint`.
fn paint_color(c: vec2<f32>, at: u32) -> vec4<f32> {
    let head = row(at);
    let s = head.z;
    let p = c / s;
    let a = row(at + 1u);
    switch u32(head.x) {
        case 1u: { // linear
            let d = a.zw - a.xy;
            let len2 = d.x * d.x + d.y * d.y;
            var t = 0.0;
            if len2 > 0.0 {
                t = ((p.x - a.x) * d.x + (p.y - a.y) * d.y) / len2;
            }
            return stops_at(at + 2u, u32(head.y), t) / 255.0;
        }
        case 2u: { // checker
            let cell = a.z;
            let i = i32(floor((p.x - a.x) / cell)) + i32(floor((p.y - a.y) / cell));
            if (i & 1) == 0 {
                return row(at + 2u) / 255.0;
            }
            return row(at + 3u) / 255.0;
        }
        case 3u: { // stripes
            let period = a.x;
            let x = p.x - p.y - a.y;
            let t = x - period * floor(x / period);
            let half = period / 2.0;
            // Distance to the nearest stripe edge, along x - y; positive inside.
            var d: f32;
            if t < half {
                d = min(t, half - t);
            } else {
                d = -min(t - half, period - t);
            }
            let cov = sat(d * s / SQRT_2 + 0.5);
            let col = row(at + 2u);
            return vec4(col.rgb, floor(col.a * cov + 0.5)) / 255.0;
        }
        default: {
            return vec4(0.0);
        }
    }
}

// Polygon corner `i` of those from data row `at` on, two per row.
fn corner(at: u32, i: u32) -> vec2<f32> {
    let r = row(at + i / 2u);
    if (i & 1u) == 1u {
        return r.zw;
    }
    return r.xy;
}

// For sample row `y`: which of the sample columns `xs` have edge a -> b
// crossing at or left of them (1) or not (0), the CPU's `fill_polygon`
// test `x >= a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y)`. Multiplied out,
// because GPU division isn't correctly rounded: a crossing landing
// exactly on a sample (common with round coordinates) would then fall on
// the wrong side.
fn crossings(a: vec2<f32>, b: vec2<f32>, y: f32, xs: vec4<f32>) -> vec4<u32> {
    if (a.y > y) == (b.y > y) {
        return vec4(0u);
    }
    let dy = b.y - a.y;
    let lhs = (xs - a.x) * dy;
    let rhs = vec4((y - a.y) * (b.x - a.x));
    if dy > 0.0 {
        return select(vec4(0u), vec4(1u), lhs >= rhs);
    }
    return select(vec4(0u), vec4(1u), lhs <= rhs);
}

// `fill_polygon`: 4x4 samples per pixel, even-odd rule. A sample is inside
// when an odd number of edges cross its row at or left of it, which is
// what the CPU's sorted crossing pairs amount to.
fn polygon_cov(c: vec2<f32>, at: u32, n: u32) -> f32 {
    let px = floor(c);
    let ys = px.y + vec4(0.125, 0.375, 0.625, 0.875);
    let xs = px.x + vec4(0.125, 0.375, 0.625, 0.875);
    var n0 = vec4(0u);
    var n1 = vec4(0u);
    var n2 = vec4(0u);
    var n3 = vec4(0u);
    var a = corner(at, n - 1u);
    for (var i = 0u; i < n; i++) {
        let b = corner(at, i);
        if max(a.y, b.y) > ys.x && min(a.y, b.y) <= ys.w {
            n0 += crossings(a, b, ys.x, xs);
            n1 += crossings(a, b, ys.y, xs);
            n2 += crossings(a, b, ys.z, xs);
            n3 += crossings(a, b, ys.w, xs);
        }
        a = b;
    }
    let odd = (n0 & vec4(1u)) + (n1 & vec4(1u)) + (n2 & vec4(1u)) + (n3 & vec4(1u));
    return f32(odd.x + odd.y + odd.z + odd.w) / 16.0;
}

// 0 to 1 with a slow start and end.
fn smoother(x: f32) -> f32 {
    let t = sat(x);
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

// `ShadowShape` in render/stroke.rs. p: the middle of the fade; q: (its
// corner radius, half its width, corner radius of the box, peak); r: the
// box, inside which nothing is drawn.
fn shadow_cov(c: vec2<f32>, p: vec4<f32>, q: vec4<f32>, r: vec4<f32>) -> f32 {
    let show = sat(sdf_rrect(c, r, q.z) + 1.5);
    if show <= 0.0 {
        return 0.0;
    }
    let past = max(max(p.xy + q.x - c, c - (p.zw - q.x)), vec2(0.0));
    let d = length(past) - q.x;
    let k = 0.5 / q.y;
    let thick = min(p.z - p.x, p.w - p.y);
    return (smoother((q.y - d) * k) - smoother((q.y - d - thick) * k)) * q.w * show;
}

// `hole_depth` in render/stroke.rs: how far inside the inner edge of a
// border with sides `w` (left, top, right, bottom) thick `c` is.
fn hole_depth(c: vec2<f32>, r: vec4<f32>, rad: f32, w: vec4<f32>) -> f32 {
    let lo = c - (r.xy + w.xy);
    let hi = r.zw - w.zw - c;
    let near = lo < hi;
    let d = select(hi, lo, near);
    let e = max(rad - select(w.zw, w.xy, near), vec2(0.0));
    if e.x > 0.0 && e.y > 0.0 && d.x < e.x && d.y < e.y {
        let p = e - d;
        let k0 = length(p / e);
        let k1 = length(p / (e * e));
        if k1 > 0.0 {
            return k0 * (1.0 - k0) / k1;
        }
        return min(e.x, e.y);
    }
    return min(d.x, d.y);
}

// How far pieces of a stroke overlap, as in render/stroke.rs.
const SLACK: f32 = 0.01;

// Coverage as far as one end of a segment decides it; `kind` is 0 where
// another piece goes on, 1 for a straight end, 2 for a round one.
fn end_cov(along: f32, kind: f32, d: vec2<f32>, half: f32) -> f32 {
    if kind == 1.0 {
        return sat(along + 0.5);
    }
    if along >= -SLACK {
        return 1.0;
    }
    if kind == 2.0 {
        return sat(half - length(d) + 0.5);
    }
    return 0.0;
}

// One `Piece` of a stroke (render/stroke.rs describes the rows).
fn piece_cov(c: vec2<f32>, a: vec4<f32>, b: vec4<f32>, half: f32) -> f32 {
    let d = c - a.xy;
    if b.z == 0.0 {
        let v = a.zw - a.xy;
        let l = length(v);
        var u = vec2(1.0, 0.0);
        if l > 0.0 {
            u = v / l;
        }
        let along = dot(d, u);
        let ends = min(end_cov(along, b.x, d, half), end_cov(l - along, b.y, d - v, half));
        return min(ends, sat(half - abs(d.y * u.x - d.x * u.y) + 0.5));
    }
    let u = a.zw;
    let v = b.xy;
    if dot(d, u) < -SLACK || dot(d, v) > SLACK {
        return 0.0;
    }
    let nu = vec2(u.y, -u.x) * b.w;
    let nv = vec2(v.y, -v.x) * b.w;
    var m = min(half - dot(d, nu), half - dot(d, nv));
    if b.z == 2.0 {
        let l = length(nu + nv);
        var n = u;
        if l > 1e-3 {
            n = (nu + nv) / l;
        }
        m = min(m, half * l / 2.0 - dot(d, n));
    }
    return sat(m + 0.5);
}

fn pieces_cov(c: vec2<f32>, at: u32, n: u32, half: f32) -> f32 {
    var cov = 0.0;
    for (var i = 0u; i < n && cov < 1.0; i++) {
        cov = max(cov, piece_cov(c, row(at + 2u * i), row(at + 2u * i + 1u), half));
    }
    return cov;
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
            cov = area_cov(c, in);
        }
        case 9u: { // POLYGON: k.y data row of the corners, k.z how many
            cov = polygon_cov(c, in.k.y, in.k.z);
        }
        case 10u: { // SHADOW
            cov = shadow_cov(c, in.p, in.q, in.r);
        }
        case 11u: { // SIDES: q.x radius, r the widths left, top, right, bottom
            let outer = sat(0.5 - sdf_rrect(c, in.p, in.q.x));
            cov = max(outer - sat(0.5 + hole_depth(c, in.p, in.q.x, in.r)), 0.0);
        }
        case 12u: { // PIECES: k.y their first data row, k.z how many
            cov = pieces_cov(c, in.k.y, in.k.z, in.q.x);
        }
        default: {}
    }
    // k.w: 0 for a solid `color`, else 1 + the data row of a paint,
    // faded by `color.a` (the opacity).
    var color = in.color;
    if in.k.w != 0u && cov > 0.0 {
        let pc = paint_color(c, in.k.w - 1u);
        color = vec4(pc.rgb, pc.a * in.color.a);
    }
    let a = color.a * cov;
    return vec4(color.rgb * a, a);
}
