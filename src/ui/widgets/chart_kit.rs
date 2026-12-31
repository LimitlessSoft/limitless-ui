//! Pieces every chart widget shares: series colors, round axis steps,
//! number formats, smooth curves, area fills, legends and the hover box.

use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::{Canvas, Paint};
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::theme;
use crate::ui::widget::{Constraints, Sizing};

/// Space inside a chart's edges.
pub(super) const PAD: f32 = 8.0;
/// Side of a legend / hover box color square.
pub(super) const SWATCH: f32 = 10.0;
pub(super) const LINE_WIDTH: f32 = 2.0;

/// Series colors, in order, for series without their own color.
pub(super) const PALETTE: [u32; 8] = [0x4F7DF3, 0xF2A33A, 0x3FB68B, 0xE0457B, 0x9B6BF2, 0x2BB3C0, 0xD4C04A, 0x8A93A6];

/// The `i`-th palette color (wrapping around).
pub(super) fn palette(i: usize) -> Color {
    Color::rgb(PALETTE[i % PALETTE.len()])
}

/// Turns a value into the text shown for it.
pub(super) type Format = Rc<dyn Fn(f32) -> String>;

/// `color` with its alpha multiplied by `a` (0..=1).
pub(super) fn fade(color: Color, a: f32) -> Color {
    Color { a: (color.a as f32 * a.clamp(0.0, 1.0)).round() as u8, ..color }
}

/// The color `t` (0..=1) of the way from `a` to `b`.
pub(super) fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: m(a.a, b.a) }
}

/// White or near-black, whichever reads better on `background`.
pub(super) fn text_on(background: Color) -> Color {
    let l = 0.299 * background.r as f32 + 0.587 * background.g as f32 + 0.114 * background.b as f32;
    if l > 150.0 {
        Color::rgb(0x1A1C22)
    } else {
        Color::rgb(0xFFFFFF)
    }
}

/// Font size of axis labels, legends and hover boxes.
pub(super) fn small_font() -> f32 {
    theme::current().font_size * 0.75
}

pub(super) fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w.max(0.0), h.max(0.0)))
}

/// A rect between two y positions, whichever is higher.
pub(super) fn span(x: f32, w: f32, y0: f32, y1: f32) -> Rect {
    rect(x, y0.min(y1), w, (y1 - y0).abs())
}

/// The size a chart takes: `Fill` takes all the room offered (natural size
/// if unlimited), `Fixed` its value, `Fit` the natural size.
pub(super) fn pick_size(width: Sizing, height: Sizing, constraints: Constraints, natural: Size) -> Size {
    let pick = |sizing: Sizing, max: f32, natural: f32| match sizing {
        Sizing::Fill if max.is_finite() => max,
        Sizing::Fixed(v) => v,
        _ => natural,
    };
    constraints
        .constrain(Size::new(pick(width, constraints.max.w, natural.w), pick(height, constraints.max.h, natural.h)))
}

/// A round step (1, 2, 2.5 or 5 times a power of ten) splitting `range`
/// into about `ticks` parts.
pub(super) fn nice_step(range: f32, ticks: usize) -> f32 {
    let raw = range / ticks.max(1) as f32;
    let mag = 10f32.powf(raw.log10().floor());
    let n = raw / mag;
    let m = if n <= 1.0 {
        1.0
    } else if n <= 2.0 {
        2.0
    } else if n <= 2.5 {
        2.5
    } else if n <= 5.0 {
        5.0
    } else {
        10.0
    };
    m * mag
}

/// Widen `(lo, hi)` to whole steps. Returns `(lo, hi, step)`.
pub(super) fn nice_range(lo: f32, hi: f32, ticks: usize) -> (f32, f32, f32) {
    let (lo, hi) = if hi - lo < 1e-6 { (lo - 1.0, hi + 1.0) } else { (lo, hi) };
    let step = nice_step(hi - lo, ticks);
    ((lo / step).floor() * step, (hi / step).ceil() * step, step)
}

/// The values from `lo` to `hi` (inclusive) `step` apart.
pub(super) fn ticks(lo: f32, hi: f32, step: f32) -> impl Iterator<Item = f32> {
    let n = ((hi - lo) / step + 0.5).floor().max(0.0) as usize;
    (0..=n).map(move |i| lo + step * i as f32)
}

/// `v` with as many decimals as `step` needs, large values shortened.
pub(super) fn format_value(v: f32, step: f32) -> String {
    let (v, step, suffix) = if step.abs() >= 1e6 {
        (v / 1e6, step / 1e6, "M")
    } else if step.abs() >= 1e3 {
        (v / 1e3, step / 1e3, "k")
    } else {
        (v, step, "")
    };
    let decimals = (0..6)
        .find(|&d| {
            let scaled = step * 10f32.powi(d);
            (scaled - scaled.round()).abs() < 1e-3
        })
        .unwrap_or(6) as usize;
    let v = if v.abs() < step * 1e-3 { 0.0 } else { v }; // no "-0"
    format!("{v:.decimals$}{suffix}")
}

/// `v` with at most two decimals and no trailing zeros.
pub(super) fn plain(v: f32) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

/// The default `Format`: `plain`.
pub(super) fn plain_format() -> Format {
    Rc::new(plain)
}

/// `part` of `total` as a percentage, e.g. "42.5%".
pub(super) fn percent(part: f32, total: f32) -> String {
    if total <= 0.0 {
        return "0%".into();
    }
    let p = part / total * 100.0;
    if p >= 10.0 || p == p.round() {
        format!("{p:.0}%")
    } else {
        format!("{p:.1}%")
    }
}

/// Points along a smooth curve through `points` (sorted by x), which
/// never overshoots: between two points it stays between their values
/// (monotone cubic, Fritsch-Carlson).
pub(super) fn smooth(points: &[Point]) -> Vec<Point> {
    const STEPS: usize = 10;
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let d: Vec<f32> = points.windows(2).map(|w| (w[1].y - w[0].y) / (w[1].x - w[0].x).max(1e-6)).collect();
    let mut m = vec![0.0; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for k in 1..n - 1 {
        m[k] = if d[k - 1] * d[k] <= 0.0 { 0.0 } else { (d[k - 1] + d[k]) / 2.0 };
    }
    for k in 0..n - 1 {
        if d[k] == 0.0 {
            m[k] = 0.0;
            m[k + 1] = 0.0;
            continue;
        }
        let (a, b) = (m[k] / d[k], m[k + 1] / d[k]);
        let s = a * a + b * b;
        if s > 9.0 {
            let t = 3.0 / s.sqrt();
            m[k] = t * a * d[k];
            m[k + 1] = t * b * d[k];
        }
    }
    let mut out = Vec::with_capacity((n - 1) * STEPS + 1);
    for k in 0..n - 1 {
        let (p0, p1) = (points[k], points[k + 1]);
        let h = p1.x - p0.x;
        for s in 0..STEPS {
            let t = s as f32 / STEPS as f32;
            let (t2, t3) = (t * t, t * t * t);
            let y = (2.0 * t3 - 3.0 * t2 + 1.0) * p0.y
                + (t3 - 2.0 * t2 + t) * h * m[k]
                + (-2.0 * t3 + 3.0 * t2) * p1.y
                + (t3 - t2) * h * m[k + 1];
            out.push(Point::new(p0.x + t * h, y));
        }
    }
    out.push(points[n - 1]);
    out
}

/// The y of the polyline `line` (sorted by x) at `x`, clamped to its ends.
#[cfg(test)]
pub(super) fn y_at(line: &[Point], x: f32) -> f32 {
    let i = line.partition_point(|p| p.x < x);
    if i == 0 {
        return line[0].y;
    }
    if i >= line.len() {
        return line[line.len() - 1].y;
    }
    let (a, b) = (line[i - 1], line[i]);
    let t = if b.x > a.x { (x - a.x) / (b.x - a.x) } else { 0.0 };
    a.y + (b.y - a.y) * t
}

/// What an area is filled down (or up) to.
pub(super) enum Floor<'a> {
    /// A horizontal line at this y.
    Level(f32),
    /// Another polyline, sorted by x (e.g. the top of the series below).
    Line(&'a [Point]),
}

/// Fill between the polyline `top` and `floor`. With `gradient` the fill
/// fades from `color` near the line to nearly clear at the floor.
pub(super) fn fill_area(canvas: &mut Canvas, top: &[Point], floor: Floor, color: Color, gradient: bool) {
    if top.len() < 2 {
        return;
    }
    let (x0, x1) = (top[0].x, top[top.len() - 1].x);
    let mut y0 = f32::INFINITY;
    let mut y1 = f32::NEG_INFINITY;
    for p in top {
        y0 = y0.min(p.y);
        y1 = y1.max(p.y);
    }
    match floor {
        Floor::Level(y) => {
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
        Floor::Line(line) => line.iter().for_each(|p| {
            y0 = y0.min(p.y);
            y1 = y1.max(p.y);
        }),
    }
    let level;
    let bottom: &[Point] = match floor {
        Floor::Level(y) => {
            level = [Point::new(x0, y), Point::new(x1, y)];
            &level
        }
        Floor::Line(line) => line,
    };
    if !gradient {
        canvas.fill_area(top, bottom, color);
        return;
    }
    // Strong near the top of the area, fading out toward its bottom.
    let (strong, weak) = (0.45, 0.04);
    let paint = Paint::linear(
        Point::new(x0, y0),
        Point::new(x0, y0 + (y1 - y0).max(1.0)),
        fade(color, strong),
        fade(color, weak),
    );
    canvas.fill_area(top, bottom, paint);
}

/// A line through `points`, in order.
pub(super) fn stroke_polyline(canvas: &mut Canvas, points: &[Point], width: f32, color: Color) {
    for w in points.windows(2) {
        canvas.stroke_line(w[0], w[1], width, color);
    }
}

/// Fill a closed polygon (even-odd rule).
pub(super) fn fill_polygon(canvas: &mut Canvas, corners: &[Point], color: Color) {
    canvas.fill_polygon(corners, color);
}

#[cfg(test)]
pub(super) fn point_in_polygon(p: Point, corners: &[Point]) -> bool {
    let mut inside = false;
    for (i, a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            inside = !inside;
        }
    }
    inside
}

/// A chart for screen readers: what kind it is, and `lines` that sum it up.
pub(super) fn access_chart(kind: &str, lines: Vec<String>) -> AccessNode {
    const MOST: usize = 12;
    let more = lines.len().saturating_sub(MOST);
    let mut text = lines.into_iter().take(MOST).collect::<Vec<_>>().join("; ");
    if more > 0 {
        text.push_str(&format!("; and {more} more"));
    }
    AccessNode::new(AccessRole::Figure).name(kind).description(text)
}

/// "Sales: 12 values, 3 to 40, last 18".
pub(super) fn access_values(name: &str, values: &[f32], format: &dyn Fn(f32) -> String) -> String {
    let known: Vec<f32> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let Some(&last) = known.last() else { return format!("{name}: no values") };
    let (lo, hi) = known.iter().fold((last, last), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    format!("{name}: {} values, {} to {}, last {}", known.len(), format(lo), format(hi), format(last))
}

/// An entry of a legend that hides and shows its series.
pub(super) fn access_toggle(name: &str, shown: bool, rect: Rect) -> AccessNode {
    AccessNode::new(AccessRole::CheckBox).name(name).checked(shown).rect(rect).clickable()
}

/// A filled circle.
pub(super) fn dot(canvas: &mut Canvas, at: Point, radius: f32, color: Color) {
    let r = rect(at.x - radius, at.y - radius, 2.0 * radius, 2.0 * radius);
    canvas.fill_rounded_rect(r, radius, color);
}

/// A dot with a ring in the background color around it, for the point
/// under the pointer.
pub(super) fn marker(canvas: &mut Canvas, at: Point, color: Color) {
    dot(canvas, at, 5.5, theme::current().background);
    dot(canvas, at, 4.0, color);
}

/// Width a legend row of `items` takes.
pub(super) fn legend_width(text: &crate::render::text::Text, items: &[(Color, &str)]) -> f32 {
    let font = small_font();
    let w: f32 = items.iter().map(|(_, name)| SWATCH + 6.0 + text.measure(name, font).w + 14.0).sum();
    (w - 14.0).max(0.0)
}

/// Size of a hover box holding `rows`.
pub(super) fn tip_size(text: &crate::render::text::Text, rows: &[(Option<Color>, String)]) -> Size {
    let font = small_font();
    let lh = text.line_height(font);
    let inner_w = rows
        .iter()
        .map(|(c, t)| text.measure(t, font).w + if c.is_some() { SWATCH + 6.0 } else { 0.0 })
        .fold(0.0, f32::max);
    Size::new(inner_w + 2.0 * PAD, rows.len() as f32 * lh + 2.0 * PAD)
}

/// A hover box beside `mouse`, kept inside `bounds`: an optional dim title
/// row (no color) and rows with a color square.
pub(super) fn paint_tip(canvas: &mut Canvas, bounds: Rect, mouse: Point, rows: &[(Option<Color>, String)]) {
    if rows.is_empty() {
        return;
    }
    let size = tip_size(canvas.text(), rows);
    // Beside the pointer, flipped to the left near the right edge.
    let r = bounds;
    let mut x = mouse.x + 14.0;
    if x + size.w > r.x + r.w {
        x = mouse.x - 14.0 - size.w;
    }
    let y = (mouse.y - size.h / 2.0).clamp(r.y, (r.y + r.h - size.h).max(r.y));
    draw_tip(canvas, Rect::new(Point::new(x.max(r.x), y), size), rows);
}

/// Draw a hover box (sized with `tip_size`) at `tip`.
pub(super) fn draw_tip(canvas: &mut Canvas, tip: Rect, rows: &[(Option<Color>, String)]) {
    let theme = theme::current();
    let font = small_font();
    let lh = canvas.text().line_height(font);
    canvas.fill_rounded_rect(tip, theme.radius, theme.border);
    canvas.fill_rounded_rect(tip.inset(1.0), (theme.radius - 1.0).max(0.0), theme.surface);
    for (n, (color, line)) in rows.iter().enumerate() {
        let mut at = Point::new(tip.x + PAD, tip.y + PAD + n as f32 * lh);
        if let Some(color) = color {
            let swatch = rect(at.x, at.y + (lh - SWATCH) / 2.0, SWATCH, SWATCH);
            canvas.fill_rounded_rect(swatch, 2.0, *color);
            at.x += SWATCH + 6.0;
        }
        let c = if color.is_some() { theme.text } else { theme.text_dim };
        canvas.draw_text(line, at, font, c);
    }
}

/// How the points of a line series are marked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Marker {
    /// Circles on lines when the points are far enough apart, none on areas.
    #[default]
    Auto,
    None,
    Circle,
    Square,
    Diamond,
    Triangle,
}

/// Draw a point marker of `shape` with "radius" `r` at `at`. `Auto` and
/// `None` draw a circle (callers decide whether to draw at all).
pub(super) fn draw_marker(canvas: &mut Canvas, at: Point, r: f32, shape: Marker, color: Color) {
    match shape {
        Marker::Square => canvas.fill_rect(rect(at.x - r * 0.85, at.y - r * 0.85, r * 1.7, r * 1.7), color),
        Marker::Diamond => {
            let r = r * 1.2;
            let corners = [
                Point::new(at.x, at.y - r),
                Point::new(at.x + r, at.y),
                Point::new(at.x, at.y + r),
                Point::new(at.x - r, at.y),
            ];
            fill_polygon(canvas, &corners, color);
        }
        Marker::Triangle => {
            let r = r * 1.25;
            canvas.fill_triangle(
                Point::new(at.x, at.y - r),
                Point::new(at.x + r * 0.95, at.y + r * 0.7),
                Point::new(at.x - r * 0.95, at.y + r * 0.7),
                color,
            );
        }
        _ => dot(canvas, at, r, color),
    }
}

/// `points` (sorted by x) as steps: each value holds until halfway to the
/// next point, then jumps.
pub(super) fn stepped(points: &[Point]) -> Vec<Point> {
    let mut out = Vec::with_capacity(points.len() * 3);
    for (k, p) in points.iter().enumerate() {
        if k > 0 {
            let prev = points[k - 1];
            let mid = (prev.x + p.x) / 2.0;
            out.push(Point::new(mid, prev.y));
            out.push(Point::new(mid, p.y));
        }
        out.push(*p);
    }
    out
}

/// Length of a dash and of the gap after it, for dashed lines.
const DASH: f32 = 6.0;
const DASH_GAP: f32 = 4.0;

/// The pieces of the polyline `points` that a dashed line draws.
pub(super) fn dashes(points: &[Point]) -> Vec<(Point, Point)> {
    let mut out = Vec::new();
    // Distance into the current dash + gap cycle.
    let mut phase = 0.0;
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
        if len <= 0.0 {
            continue;
        }
        let at = |d: f32| Point::new(a.x + (b.x - a.x) * d / len, a.y + (b.y - a.y) * d / len);
        let mut d = 0.0;
        while d < len {
            if phase < DASH {
                let end = (d + DASH - phase).min(len);
                out.push((at(d), at(end)));
                phase += end - d;
                d = end;
            } else {
                let end = (d + DASH + DASH_GAP - phase).min(len);
                phase += end - d;
                d = end;
            }
            if phase >= DASH + DASH_GAP - 1e-4 {
                phase = 0.0;
            }
        }
    }
    out
}

/// A dashed line through `points`, in order.
pub(super) fn stroke_dashed(canvas: &mut Canvas, points: &[Point], width: f32, color: Color) {
    for (a, b) in dashes(points) {
        canvas.stroke_line(a, b, width, color);
    }
}

/// `a` moved towards `b` by `t` (0..=1).
pub(super) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Options for a value axis: fixed ends, a log scale, how many ticks and
/// how values are written.
#[derive(Clone, Default)]
pub(super) struct AxisOpts {
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub log: bool,
    pub ticks: Option<usize>,
    pub format: Option<Format>,
}

/// A value axis: its range, tick step and whether it is logarithmic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Scale {
    pub lo: f32,
    pub hi: f32,
    pub step: f32,
    pub log: bool,
}

/// Smallest value a log scale can show.
const LOG_FLOOR: f32 = 1e-6;

impl Scale {
    /// A plain linear scale.
    #[cfg(test)]
    pub fn linear(lo: f32, hi: f32, step: f32) -> Self {
        Scale { lo, hi, step, log: false }
    }

    /// A scale showing `data` (smallest, largest) in about `ticks` steps,
    /// following `opts`.
    pub fn fit(data: Option<(f32, f32)>, ticks: usize, opts: &AxisOpts) -> Self {
        let ticks = opts.ticks.unwrap_or(ticks).max(1);
        if opts.log {
            let positive = |v: f32| if v.is_finite() && v > 0.0 { Some(v) } else { None };
            let (dlo, dhi) = data.unwrap_or((1.0, 10.0));
            let lo = opts
                .min
                .and_then(positive)
                .unwrap_or_else(|| 10f32.powf(positive(dlo).unwrap_or(1.0).max(LOG_FLOOR).log10().floor()));
            let hi = opts
                .max
                .and_then(positive)
                .unwrap_or_else(|| 10f32.powf(positive(dhi).unwrap_or(10.0).max(LOG_FLOOR).log10().ceil()));
            let hi = if hi <= lo { lo * 10.0 } else { hi };
            return Scale { lo, hi, step: 1.0, log: true };
        }
        let (dlo, dhi) = data.unwrap_or((0.0, 1.0));
        let dlo = opts.min.unwrap_or(dlo);
        let dhi = opts.max.unwrap_or(dhi);
        let (nlo, nhi, step) = nice_range(dlo.min(dhi), dhi.max(dlo), ticks);
        let lo = opts.min.unwrap_or(nlo);
        let hi = opts.max.unwrap_or(nhi);
        let hi = if hi - lo < 1e-6 { lo + step } else { hi };
        Scale { lo, hi, step, log: false }
    }

    /// Where `v` sits between the ends: 0 at `lo`, 1 at `hi`.
    pub fn t(&self, v: f32) -> f32 {
        if self.log {
            let l = |v: f32| v.max(LOG_FLOOR).log10();
            (l(v) - l(self.lo)) / (l(self.hi) - l(self.lo)).max(1e-6)
        } else {
            (v - self.lo) / (self.hi - self.lo)
        }
    }

    /// The value at `t` between the ends (the opposite of `t(..)`).
    pub fn at(&self, t: f32) -> f32 {
        if self.log {
            let (a, b) = (self.lo.max(LOG_FLOOR).log10(), self.hi.max(LOG_FLOOR).log10());
            10f32.powf(a + (b - a) * t)
        } else {
            self.lo + (self.hi - self.lo) * t
        }
    }

    /// Where bars start: zero (or the nearest end), or the bottom of a log scale.
    pub fn base(&self) -> f32 {
        if self.log {
            self.lo
        } else {
            0.0_f32.clamp(self.lo, self.hi)
        }
    }

    /// The values that get a grid line and a label.
    pub fn ticks(&self) -> Vec<f32> {
        if self.log {
            let a = (self.lo.log10() - 1e-4).ceil() as i32;
            let b = (self.hi.log10() + 1e-4).floor() as i32;
            let every = (((b - a) / 8) + 1).max(1);
            return (a..=b).step_by(every as usize).map(|e| 10f32.powi(e)).collect();
        }
        let first = (self.lo / self.step - 1e-4).ceil() * self.step;
        let n = ((self.hi - first) / self.step + 1e-4).floor().max(-1.0);
        (0..=n as i64).map(|i| first + self.step * i as f32).collect()
    }

    /// The text for tick `v`.
    pub fn label(&self, v: f32, format: Option<&Format>) -> String {
        match format {
            Some(f) => f(v),
            None if self.log => format_value(v, v),
            None => format_value(v, self.step),
        }
    }

    /// The text for a value under the pointer, a bit more precise than ticks.
    pub fn value(&self, v: f32, format: Option<&Format>) -> String {
        match format {
            Some(f) => f(v),
            None if self.log => plain(v),
            None => format_value(v, self.step / 10.0),
        }
    }
}

/// A legend row whose entries can be switched off (drawn dim, with a
/// hollow square). Returns each entry's rect, for clicks.
pub(super) fn paint_toggle_legend(canvas: &mut Canvas, x: f32, y: f32, items: &[(Color, &str, bool)]) -> Vec<Rect> {
    let theme = theme::current();
    let text = canvas.text();
    let font = small_font();
    let lh = text.line_height(font);
    let mut at = x;
    let mut hits = Vec::with_capacity(items.len());
    for (color, name, off) in items {
        let start = at;
        let swatch = rect(at, y + (lh - SWATCH) / 2.0, SWATCH, SWATCH);
        if *off {
            canvas.fill_rounded_rect(swatch, 2.0, fade(*color, 0.6));
            canvas.fill_rounded_rect(swatch.inset(1.5), 1.0, theme.background);
        } else {
            canvas.fill_rounded_rect(swatch, 2.0, *color);
        }
        at += SWATCH + 6.0;
        let c = if *off { fade(theme.text_dim, 0.6) } else { theme.text };
        canvas.draw_text(name, Point::new(at, y), font, c);
        let w = text.measure(name, font).w;
        if *off {
            canvas.fill_rect(rect(at, y + lh / 2.0, w, 1.0), fade(theme.text_dim, 0.6));
        }
        at += w;
        hits.push(rect(start - 2.0, y - 2.0, at - start + 4.0, lh + 4.0));
        at += 14.0;
    }
    hits
}

/// Size of the box `draw_pill` draws for `label`.
pub(super) fn pill_size(text: &crate::render::text::Text, label: &str) -> Size {
    let font = small_font();
    Size::new(text.measure(label, font).w + 10.0, text.line_height(font) + 4.0)
}

/// Small text in a rounded box centered on `at`.
pub(super) fn draw_pill(canvas: &mut Canvas, label: &str, at: Point, fill: Color, color: Color) -> Rect {
    let size = pill_size(canvas.text(), label);
    let r = rect(at.x - size.w / 2.0, at.y - size.h / 2.0, size.w, size.h);
    canvas.fill_rounded_rect(r, 4.0_f32.min(r.h / 2.0), fill);
    canvas.draw_text(label, Point::new(r.x + 5.0, r.y + 2.0), small_font(), color);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_widened_to_round_steps() {
        assert_eq!(nice_range(3.0, 97.0, 5), (0.0, 100.0, 20.0));
        assert_eq!(nice_range(-12.0, 7.0, 4), (-15.0, 10.0, 5.0));
        // A flat series still gets a range.
        let (lo, hi, _) = nice_range(5.0, 5.0, 4);
        assert!(lo < 5.0 && hi > 5.0);
        assert_eq!(ticks(0.0, 100.0, 25.0).collect::<Vec<_>>(), [0.0, 25.0, 50.0, 75.0, 100.0]);
    }

    #[test]
    fn values_get_the_decimals_their_step_needs() {
        assert_eq!(format_value(20.0, 10.0), "20");
        assert_eq!(format_value(2.5, 2.5), "2.5");
        assert_eq!(format_value(0.25, 0.05), "0.25");
        assert_eq!(format_value(15000.0, 5000.0), "15k");
        assert_eq!(format_value(-0.00001, 1.0), "0");
        assert_eq!(plain(3.0), "3");
        assert_eq!(plain(2.50), "2.5");
        assert_eq!(plain(-0.001), "0");
        assert_eq!(percent(1.0, 3.0), "33%");
        assert_eq!(percent(1.0, 40.0), "2.5%");
    }

    #[test]
    fn smooth_curves_pass_through_the_points_without_overshoot() {
        let pts = [Point::new(0.0, 0.0), Point::new(10.0, 10.0), Point::new(20.0, 10.0), Point::new(30.0, 0.0)];
        let curve = smooth(&pts);
        for p in pts {
            assert!(curve.iter().any(|c| (c.x - p.x).abs() < 1e-4 && (c.y - p.y).abs() < 1e-4));
        }
        assert!(curve.iter().all(|c| (-1e-4..=10.0001).contains(&c.y)));
        assert!(curve.windows(2).all(|w| w[0].x < w[1].x));
    }

    #[test]
    fn y_at_interpolates_and_clamps() {
        let line = [Point::new(0.0, 0.0), Point::new(10.0, 20.0)];
        assert_eq!(y_at(&line, 5.0), 10.0);
        assert_eq!(y_at(&line, -5.0), 0.0);
        assert_eq!(y_at(&line, 50.0), 20.0);
    }

    #[test]
    fn polygons_use_even_odd() {
        let square = [Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 10.0), Point::new(0.0, 10.0)];
        assert!(point_in_polygon(Point::new(5.0, 5.0), &square));
        assert!(!point_in_polygon(Point::new(15.0, 5.0), &square));
    }

    #[test]
    fn steps_hold_until_halfway() {
        let pts = [Point::new(0.0, 5.0), Point::new(10.0, 1.0)];
        let s = stepped(&pts);
        assert_eq!(s, [Point::new(0.0, 5.0), Point::new(5.0, 5.0), Point::new(5.0, 1.0), Point::new(10.0, 1.0)]);
    }

    #[test]
    fn dashes_alternate_along_the_line() {
        let d = dashes(&[Point::new(0.0, 0.0), Point::new(25.0, 0.0)]);
        let xs: Vec<(f32, f32)> = d.iter().map(|(a, b)| (a.x, b.x)).collect();
        assert_eq!(xs, [(0.0, 6.0), (10.0, 16.0), (20.0, 25.0)]);
        // The pattern carries on round corners.
        let d = dashes(&[Point::new(0.0, 0.0), Point::new(3.0, 0.0), Point::new(3.0, 10.0)]);
        assert_eq!(d[1], (Point::new(3.0, 0.0), Point::new(3.0, 3.0)));
    }

    #[test]
    fn scales_follow_their_options() {
        let s = Scale::fit(Some((3.0, 97.0)), 5, &AxisOpts::default());
        assert_eq!((s.lo, s.hi, s.step), (0.0, 100.0, 20.0));
        assert_eq!(s.t(50.0), 0.5);
        let fixed = AxisOpts { min: Some(10.0), max: Some(50.0), ..Default::default() };
        let s = Scale::fit(Some((3.0, 97.0)), 4, &fixed);
        assert_eq!((s.lo, s.hi), (10.0, 50.0));
        assert_eq!(s.ticks(), [10.0, 20.0, 30.0, 40.0, 50.0]);
        let log = AxisOpts { log: true, ..Default::default() };
        let s = Scale::fit(Some((3.0, 4200.0)), 4, &log);
        assert_eq!((s.lo, s.hi), (1.0, 10000.0));
        assert_eq!(s.ticks(), [1.0, 10.0, 100.0, 1000.0, 10000.0]);
        assert!((s.t(100.0) - 0.5).abs() < 1e-5);
        assert!((s.at(0.5) - 100.0).abs() < 1e-2);
        assert_eq!(s.base(), 1.0);
        assert_eq!(s.label(1000.0, None), "1k");
        let f: Format = Rc::new(|v| format!("${v}"));
        assert_eq!(s.label(10.0, Some(&f)), "$10");
    }
}
