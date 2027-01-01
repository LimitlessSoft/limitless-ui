use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Sizing, Widget, WidgetBase};

use super::chart_kit::{draw_tip, fade, palette, percent, plain_format, rect, small_font, tip_size, Format, SWATCH};

/// Width used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL_W: f32 = 360.0;
/// Space between two segments.
const GAP: f32 = 3.0;
/// Height of the marker triangle above the bar.
const MARKER_H: f32 = 7.0;
/// Space between the bar and the legend, and between legend entries.
const LEGEND_GAP: f32 = 10.0;
const ENTRY_GAP: f32 = 16.0;

type ClickFn = Box<dyn FnMut(&BarSegment, usize, &str)>;

#[derive(Clone, Debug, PartialEq)]
struct Segment {
    name: String,
    value: f32,
    color: Option<Color>,
}

/// One horizontal bar split into parts, each as long as its share of the
/// total: how a whole divides up, e.g. traffic by source. A legend under
/// the bar names each part with its percentage; hovering a part shows its
/// value.
///
/// ```ignore
/// let bar = BarSegment::new()
///     .segment("Direct", 420.0)
///     .segment("Search", 310.0)
///     .segment("Social", 120.0)
///     .marker(Some(0.62)); // a pointer above 62% of the bar
/// ```
///
/// `.inline_labels(true)` writes each part's share on it (best with a
/// thick bar), `.legend_values(true)` puts values instead of percentages
/// in the legend, and `on_click` hears which part was clicked.
///
/// Width: `Sizing::Fill` (default), `Sizing::Fixed(px)` or `Sizing::Fit`
/// (360); the height fits the bar and the legend.
///
/// Cloning gives another handle to the same bar, not a copy.
#[derive(Clone)]
pub struct BarSegment(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    segments: RefCell<Vec<Segment>>,
    thickness: Cell<f32>,
    legend: Cell<bool>,
    marker: Cell<Option<f32>>,
    format: RefCell<Format>,
    width: Cell<Sizing>,
    inline_labels: Cell<bool>,
    legend_values: Cell<bool>,
    on_click: RefCell<Option<ClickFn>>,
}

impl Default for BarSegment {
    fn default() -> Self {
        Self::new()
    }
}

/// Where each part of the bar goes.
struct Frame {
    bar: Rect,
    /// `(segment index, x, width)` of every part wider than nothing.
    parts: Vec<(usize, f32, f32)>,
    total: f32,
}

impl BarSegment {
    pub fn new() -> Self {
        BarSegment(Rc::new(Inner {
            base: WidgetBase::default(),
            segments: RefCell::new(Vec::new()),
            thickness: Cell::new(10.0),
            legend: Cell::new(true),
            marker: Cell::new(None),
            format: RefCell::new(plain_format()),
            width: Cell::new(Sizing::Fill),
            inline_labels: Cell::new(false),
            legend_values: Cell::new(false),
            on_click: RefCell::new(None),
        }))
    }

    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    /// Add a part, for building. Negative values count as zero.
    pub fn segment(self, name: impl Into<String>, value: f32) -> Self {
        self.add_segment(name, value, None);
        self
    }

    /// Add a part with its own color.
    pub fn segment_colored(self, name: impl Into<String>, value: f32, color: Color) -> Self {
        self.add_segment(name, value, Some(color));
        self
    }

    /// Height of the bar (default 10).
    pub fn thickness(self, px: f32) -> Self {
        self.0.thickness.set(px.max(1.0));
        self
    }

    /// Show the names and percentages under the bar (default true).
    pub fn legend(self, show: bool) -> Self {
        self.0.legend.set(show);
        self
    }

    /// A pointer above the bar at `at` (0 = left end, 1 = right end), e.g.
    /// a target or the current position. `None` hides it.
    pub fn marker(self, at: Option<f32>) -> Self {
        self.set_marker(at);
        self
    }

    /// How values are written in the hover box, e.g. `|v| format!("{v:.0} GB")`.
    pub fn format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        *self.0.format.borrow_mut() = Rc::new(f);
        self
    }

    /// Write each part's share on it, where it fits (default false).
    pub fn inline_labels(self, show: bool) -> Self {
        self.0.inline_labels.set(show);
        self
    }

    /// Show formatted values in the legend instead of percentages
    /// (default false).
    pub fn legend_values(self, show: bool) -> Self {
        self.0.legend_values.set(show);
        self
    }

    /// What to do when a part is clicked. The function gets this bar, the
    /// part's index (in the order added) and its name.
    pub fn on_click(&self, f: impl FnMut(&BarSegment, usize, &str) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    pub fn add_segment(&self, name: impl Into<String>, value: f32, color: Option<Color>) {
        self.0.segments.borrow_mut().push(Segment { name: name.into(), value, color });
    }

    /// Replace every part, e.g. with fresh data.
    pub fn set_segments<S: Into<String>>(&self, segments: impl IntoIterator<Item = (S, f32)>) {
        *self.0.segments.borrow_mut() =
            segments.into_iter().map(|(name, value)| Segment { name: name.into(), value, color: None }).collect();
    }

    pub fn set_marker(&self, at: Option<f32>) {
        self.0.marker.set(at.map(|a| a.clamp(0.0, 1.0)));
    }

    fn color_of(&self, index: usize, segment: &Segment) -> Color {
        segment.color.unwrap_or_else(|| palette(index))
    }

    fn total(&self) -> f32 {
        self.0.segments.borrow().iter().map(|s| s.value.max(0.0)).filter(|v| v.is_finite()).sum()
    }

    /// Legend entry of segment `i`: its name and percentage (or value).
    fn entry(&self, segment: &Segment, total: f32) -> String {
        format!("{}  {}", segment.name, self.amount(segment, total))
    }

    /// The percentage (or value) shown after a segment's name.
    fn amount(&self, segment: &Segment, total: f32) -> String {
        if self.0.legend_values.get() {
            (self.0.format.borrow())(segment.value)
        } else {
            percent(segment.value.max(0.0), total)
        }
    }

    /// The part under `m`, if any.
    fn part_at(&self, f: &Frame, m: Point) -> Option<usize> {
        let band = rect(f.bar.x, f.bar.y - 3.0, f.bar.w, f.bar.h + 6.0);
        if !band.contains(m) {
            return None;
        }
        f.parts.iter().find(|(_, x, w)| m.x >= *x - GAP / 2.0 && m.x < x + w + GAP / 2.0).map(|p| p.0)
    }

    fn fire_click(&self, index: usize) {
        let Some(mut f) = self.0.on_click.borrow_mut().take() else { return };
        let name = self.0.segments.borrow().get(index).map(|s| s.name.clone()).unwrap_or_default();
        f(self, index, &name);
        let mut slot = self.0.on_click.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// The legend entries in rows that fit `width`: `(segment, x offset)`.
    fn legend_rows(&self, text: &Text, width: f32) -> Vec<Vec<(usize, f32)>> {
        let font = small_font();
        let total = self.total();
        let mut rows: Vec<Vec<(usize, f32)>> = Vec::new();
        let mut x = 0.0;
        for (i, s) in self.0.segments.borrow().iter().enumerate() {
            let w = SWATCH + 6.0 + text.measure(&self.entry(s, total), font).w;
            if rows.is_empty() || (x > 0.0 && x + w > width) {
                rows.push(Vec::new());
                x = 0.0;
            }
            rows.last_mut().unwrap().push((i, x));
            x += w + ENTRY_GAP;
        }
        rows
    }

    fn bar_top(&self) -> f32 {
        self.rect().y + if self.0.marker.get().is_some() { MARKER_H + 2.0 } else { 0.0 }
    }

    fn frame(&self) -> Frame {
        let r = self.rect();
        let bar = rect(r.x, self.bar_top(), r.w, self.0.thickness.get());
        let segments = self.0.segments.borrow();
        let total = self.total();
        let shown: Vec<usize> =
            (0..segments.len()).filter(|&i| segments[i].value.is_finite() && segments[i].value > 0.0).collect();
        let room = (bar.w - GAP * shown.len().saturating_sub(1) as f32).max(0.0);
        let mut x = bar.x;
        let mut parts = Vec::new();
        for i in shown {
            let w = if total > 0.0 { room * segments[i].value / total } else { 0.0 };
            parts.push((i, x, w));
            x += w + GAP;
        }
        Frame { bar, parts, total }
    }
}

impl Widget for BarSegment {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let segments = self.0.segments.borrow();
        let frame = self.frame();
        let mut node = AccessNode::new(AccessRole::List);
        for (i, segment) in segments.iter().enumerate() {
            let place = frame.parts.iter().find(|p| p.0 == i);
            let at = place.map_or(frame.bar, |&(_, x, w)| rect(x, frame.bar.y, w, frame.bar.h));
            let mut part = AccessNode::new(AccessRole::ListItem)
                .name(&segment.name)
                .value(self.amount(segment, frame.total))
                .rect(at)
                .position(i, segments.len());
            part.clickable = self.0.on_click.borrow().is_some();
            node.push_part(i as u64, part);
        }
        Some(node)
    }

    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        let (Some(i), AccessAction::Click) = (part, action) else { return false };
        self.fire_click(i as usize);
        true
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let w = match self.0.width.get() {
            Sizing::Fill if constraints.max.w.is_finite() => constraints.max.w,
            Sizing::Fixed(v) => v,
            _ => NATURAL_W,
        };
        let w = constraints.constrain(Size::new(w, 0.0)).w;
        let mut h = self.0.thickness.get();
        if self.0.marker.get().is_some() {
            h += MARKER_H + 2.0;
        }
        if self.0.legend.get() && !self.0.segments.borrow().is_empty() {
            let rows = self.legend_rows(text, w).len();
            h += LEGEND_GAP + rows as f32 * (text.line_height(small_font()) + 4.0) - 4.0;
        }
        let size = constraints.constrain(Size::new(w, h));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        let f = self.frame();
        let segments = self.0.segments.borrow();
        let hovered = input.mouse.and_then(|m| self.part_at(&f, m));

        if f.parts.is_empty() {
            canvas.fill_rounded_rect(f.bar, f.bar.h / 2.0, theme.border);
        }
        let radius = (f.bar.h / 2.0).min(4.0);
        for &(i, x, w) in &f.parts {
            let color = self.color_of(i, &segments[i]);
            let color = if hovered.is_some_and(|h| h != i) { fade(color, 0.35) } else { color };
            canvas.fill_rounded_rect(rect(x, f.bar.y, w, f.bar.h), radius.min(w / 2.0), color);
        }
        if self.0.inline_labels.get() {
            let text = canvas.text();
            let font = small_font();
            let lh = text.line_height(font);
            for &(i, x, w) in &f.parts {
                let label = percent(segments[i].value.max(0.0), f.total);
                let tw = text.measure(&label, font).w;
                if tw + 6.0 <= w && lh <= f.bar.h + 2.0 {
                    let at = Point::new(x + (w - tw) / 2.0, f.bar.y + (f.bar.h - lh) / 2.0);
                    canvas.draw_text(&label, at, font, Color::rgb(0xFFFFFF));
                }
            }
        }

        if let Some(at) = self.0.marker.get() {
            let x = f.bar.x + f.bar.w * at;
            let y = self.rect().y;
            canvas.fill_triangle(
                Point::new(x - MARKER_H * 0.7, y),
                Point::new(x + MARKER_H * 0.7, y),
                Point::new(x, y + MARKER_H),
                theme.text,
            );
        }

        if self.0.legend.get() {
            let text = canvas.text();
            let font = small_font();
            let lh = text.line_height(font);
            let top = f.bar.y + f.bar.h + LEGEND_GAP;
            for (row, entries) in self.legend_rows(text, f.bar.w).iter().enumerate() {
                let y = top + row as f32 * (lh + 4.0);
                for &(i, dx) in entries {
                    let s = &segments[i];
                    let x = f.bar.x + dx;
                    let swatch = rect(x, y + (lh - SWATCH) / 2.0, SWATCH, SWATCH);
                    canvas.fill_rounded_rect(swatch, 2.0, self.color_of(i, s));
                    let name_x = x + SWATCH + 6.0;
                    canvas.draw_text(&s.name, Point::new(name_x, y), font, theme.text);
                    let pct_x = name_x + text.measure(&format!("{}  ", s.name), font).w;
                    let pct = self.amount(s, f.total);
                    canvas.draw_text(&pct, Point::new(pct_x, y), font, theme.text_dim);
                }
            }
        }

        if let (Some(i), Some(mouse)) = (hovered, input.mouse) {
            let s = &segments[i];
            let format = self.0.format.borrow().clone();
            let line = format!("{}: {} ({})", s.name, format(s.value), percent(s.value, f.total));
            let rows = [(Some(self.color_of(i, s)), line)];
            // Just under the bar (over the legend), centered on the pointer
            // but kept within the bar's width.
            let size = tip_size(canvas.text(), &rows);
            let x = (mouse.x - size.w / 2.0).clamp(f.bar.x, (f.bar.x + f.bar.w - size.w).max(f.bar.x));
            draw_tip(canvas, Rect::new(Point::new(x, f.bar.y + f.bar.h + 6.0), size), &rows);
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if self.0.on_click.borrow().is_none() {
            return;
        }
        let f = self.frame();
        let (a, b) = (self.part_at(&f, press), self.part_at(&f, release));
        if let (Some(i), true) = (b, a == b) {
            let bar = self.clone();
            out.push(Box::new(move || bar.fire_click(i)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_share_the_bar_by_value() {
        let bar = BarSegment::new().segment("a", 1.0).segment("none", 0.0).segment("b", 3.0);
        bar.0.base.set_rect(rect(0.0, 0.0, 100.0 + GAP, 10.0));
        let f = bar.frame();
        assert_eq!(f.total, 4.0);
        assert_eq!(f.parts.len(), 2);
        assert_eq!(f.parts[0], (0, 0.0, 25.0));
        assert_eq!(f.parts[1], (2, 25.0 + GAP, 75.0));
    }
}
