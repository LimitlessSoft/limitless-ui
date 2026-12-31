use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};
use crate::ui::widgets::display_kit;

/// Space inside the card's edge.
const PAD: f32 = 16.0;
/// Space between the title, the value and the change line.
const ROW_GAP: f32 = 4.0;
/// Title and caption size, and value size, as shares of the theme's font size.
const SMALL: f32 = 0.85;
const BIG: f32 = 1.75;
/// Size of the title's icon.
const ICON: f32 = 16.0;
/// Size of the change's arrow.
const ARROW: f32 = 8.0;
/// Size of the trend line.
const TREND_W: f32 = 84.0;
/// Narrowest a card is by itself.
const MIN_W: f32 = 180.0;
const GOOD: Color = Color::rgb(0x3FB950);
const BAD: Color = Color::rgb(0xF85149);

/// A key number on a card (a KPI): a title, a big value, and optionally
/// its change with an up/down arrow colored good or bad, a caption, an
/// icon, and a small trend line.
///
/// ```ignore
/// let revenue = Stat::new("Revenue", "$45,231")
///     .icon(Icon::Chart)
///     .delta(12.5)                // "▲ 12.5%" in green
///     .caption("vs last month")
///     .trend(&[3.0, 4.0, 3.5, 5.0, 6.2]);
/// let churn = Stat::new("Churn", "2.1%").delta(-0.4).invert(true); // down is good
/// revenue.set_value("$46,002");
/// ```
///
/// Cloning gives another handle to the same card, not a copy.
#[derive(Clone)]
pub struct Stat(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    title: RefCell<String>,
    value: RefCell<String>,
    delta: Cell<Option<f32>>,
    /// Shown instead of the formatted delta.
    delta_text: RefCell<Option<String>>,
    /// A falling number is good (e.g. costs, errors).
    invert: Cell<bool>,
    caption: RefCell<String>,
    icon: Cell<Option<Icon>>,
    trend: RefCell<Vec<f32>>,
    width: Cell<Option<f32>>,
}

impl Stat {
    pub fn new(title: impl Into<String>, value: impl Into<String>) -> Self {
        Stat(Rc::new(Inner {
            base: WidgetBase::default(),
            title: RefCell::new(title.into()),
            value: RefCell::new(value.into()),
            delta: Cell::new(None),
            delta_text: RefCell::new(None),
            invert: Cell::new(false),
            caption: RefCell::new(String::new()),
            icon: Cell::new(None),
            trend: RefCell::new(Vec::new()),
            width: Cell::new(None),
        }))
    }

    /// The change in percent; shown as "▲ 12.5%" / "▼ 3%" in green or red.
    pub fn delta(self, percent: f32) -> Self {
        self.set_delta(Some(percent));
        self
    }

    /// Text for the change instead of the percentage, e.g. "+$1.2k"; the
    /// arrow and color still follow `delta` (set it too).
    pub fn delta_text(self, text: impl Into<String>) -> Self {
        *self.0.delta_text.borrow_mut() = Some(text.into());
        self
    }

    /// A falling number is good: down arrows are green, up arrows red.
    pub fn invert(self, on: bool) -> Self {
        self.0.invert.set(on);
        self
    }

    /// Dim text after the change, e.g. "vs last month".
    pub fn caption(self, caption: impl Into<String>) -> Self {
        *self.0.caption.borrow_mut() = caption.into();
        self
    }

    /// An icon before the title.
    pub fn icon(self, icon: Icon) -> Self {
        self.0.icon.set(Some(icon));
        self
    }

    /// A small line chart of recent values, beside the value.
    pub fn trend(self, values: &[f32]) -> Self {
        self.set_trend(values);
        self
    }

    /// Fixed card width; by default it fits its content (at least 180).
    pub fn width(self, width: f32) -> Self {
        self.0.width.set(Some(width.max(0.0)));
        self
    }

    pub fn set_value(&self, value: impl Into<String>) {
        *self.0.value.borrow_mut() = value.into();
    }

    pub fn value(&self) -> String {
        self.0.value.borrow().clone()
    }

    pub fn set_title(&self, title: impl Into<String>) {
        *self.0.title.borrow_mut() = title.into();
    }

    /// Change the delta; `None` hides the change line's arrow and number.
    pub fn set_delta(&self, percent: Option<f32>) {
        self.0.delta.set(percent);
    }

    pub fn set_trend(&self, values: &[f32]) {
        *self.0.trend.borrow_mut() = values.iter().copied().filter(|v| v.is_finite()).collect();
    }

    /// The change as shown ("12.5%"), or "" without a delta.
    pub fn delta_label(&self) -> String {
        if let Some(text) = &*self.0.delta_text.borrow() {
            return text.clone();
        }
        match self.0.delta.get() {
            Some(d) => {
                let d = d.abs();
                if (d - d.round()).abs() < 0.05 {
                    format!("{d:.0}%")
                } else {
                    format!("{d:.1}%")
                }
            }
            None => String::new(),
        }
    }

    /// Green for good news, red for bad, gray for no change.
    fn delta_color(&self) -> Color {
        match self.0.delta.get() {
            Some(d) if d != 0.0 => {
                if (d > 0.0) != self.0.invert.get() {
                    GOOD
                } else {
                    BAD
                }
            }
            _ => theme::current().text_dim,
        }
    }

    fn fonts() -> (f32, f32, f32) {
        let f = theme::current().font_size;
        (f * SMALL, f * BIG, f)
    }
}

impl Widget for Stat {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let change = match self.0.delta.get() {
            Some(d) if d > 0.0 => format!("up {}", self.delta_label()),
            Some(d) if d < 0.0 => format!("down {}", self.delta_label()),
            _ => self.delta_label(),
        };
        let caption = self.0.caption.borrow().clone();
        let all = [self.0.title.borrow().clone(), self.value(), change, caption];
        let all: Vec<String> = all.into_iter().filter(|t| !t.is_empty()).collect();
        Some(AccessNode::new(AccessRole::Label).name(all.join(", ")))
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let (small, big, _) = Self::fonts();
        let title_w =
            text.measure(&self.0.title.borrow(), small).w + if self.0.icon.get().is_some() { ICON + 6.0 } else { 0.0 };
        let value_w = text.measure(&self.0.value.borrow(), big).w
            + display_kit::bold_extra(big)
            + if self.0.trend.borrow().len() > 1 { TREND_W + 12.0 } else { 0.0 };
        let delta = self.delta_label();
        let caption = self.0.caption.borrow();
        let mut change_w = 0.0;
        if !delta.is_empty() {
            change_w += ARROW + 4.0 + text.measure(&delta, small).w + 6.0;
        }
        change_w += text.measure(&caption, small).w;
        let mut h = text.line_height(small) + ROW_GAP + text.line_height(big);
        if !delta.is_empty() || !caption.is_empty() {
            h += ROW_GAP + text.line_height(small);
        }
        let natural_w =
            self.0.width.get().unwrap_or_else(|| (title_w.max(value_w).max(change_w) + 2.0 * PAD).max(MIN_W));
        let size = constraints.constrain(Size::new(natural_w, h + 2.0 * PAD));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let r = self.rect();
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let t = theme::current();
        let (small, big, _) = Self::fonts();
        canvas.fill_rounded_rect(r, t.radius, t.border);
        canvas.fill_rounded_rect(r.inset(1.0), (t.radius - 1.0).max(0.0), t.surface);
        let small_h = canvas.text().line_height(small);
        let big_h = canvas.text().line_height(big);
        let inner = r.inset(PAD);
        canvas.with_clip(r.inset(1.0), |canvas| {
            let mut x = inner.x;
            let mut y = inner.y;
            if let Some(icon) = self.0.icon.get() {
                let a = Rect::new(Point::new(x, y + (small_h - ICON) / 2.0), Size::new(ICON, ICON));
                icons::draw(canvas, icon, a, t.text_dim);
                x += ICON + 6.0;
            }
            canvas.draw_text(&self.0.title.borrow(), Point::new(x, y), small, t.text_dim);
            y += small_h + ROW_GAP;

            let value = self.0.value.borrow();
            display_kit::draw_text(canvas, &value, Point::new(inner.x, y), big, t.text, true);
            let trend = self.0.trend.borrow();
            if trend.len() > 1 {
                let area = Rect::new(
                    Point::new(inner.x + inner.w - TREND_W, y + big_h * 0.15),
                    Size::new(TREND_W, big_h * 0.7),
                );
                let lo = trend.iter().copied().fold(f32::INFINITY, f32::min);
                let hi = trend.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let span = (hi - lo).max(f32::EPSILON);
                let step = area.w / (trend.len() - 1) as f32;
                let at =
                    |i: usize, v: f32| Point::new(area.x + step * i as f32, area.y + area.h * (1.0 - (v - lo) / span));
                let rising = trend[trend.len() - 1] >= trend[0];
                let color = if rising != self.0.invert.get() { GOOD } else { BAD };
                for i in 1..trend.len() {
                    canvas.stroke_line(at(i - 1, trend[i - 1]), at(i, trend[i]), 1.5, color);
                }
            }
            y += big_h + ROW_GAP;

            let mut x = inner.x;
            let delta = self.delta_label();
            if !delta.is_empty() {
                let color = self.delta_color();
                let cy = y + small_h / 2.0;
                match self.0.delta.get() {
                    Some(d) if d > 0.0 => canvas.fill_triangle(
                        Point::new(x, cy + ARROW / 2.0),
                        Point::new(x + ARROW, cy + ARROW / 2.0),
                        Point::new(x + ARROW / 2.0, cy - ARROW / 2.0),
                        color,
                    ),
                    Some(d) if d < 0.0 => canvas.fill_triangle(
                        Point::new(x, cy - ARROW / 2.0),
                        Point::new(x + ARROW, cy - ARROW / 2.0),
                        Point::new(x + ARROW / 2.0, cy + ARROW / 2.0),
                        color,
                    ),
                    _ => canvas.fill_rect(Rect::new(Point::new(x, cy - 1.0), Size::new(ARROW, 2.0)), color),
                }
                x += ARROW + 4.0;
                canvas.draw_text(&delta, Point::new(x, y), small, color);
                x += canvas.text().measure(&delta, small).w + 6.0;
            }
            canvas.draw_text(&self.0.caption.borrow(), Point::new(x, y), small, t.text_dim);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_label_and_color() {
        let up = Stat::new("Revenue", "$1").delta(12.5);
        assert_eq!(up.delta_label(), "12.5%");
        assert_eq!(up.delta_color(), GOOD);
        let down = Stat::new("Users", "10").delta(-3.0);
        assert_eq!(down.delta_label(), "3%");
        assert_eq!(down.delta_color(), BAD);
        let churn = Stat::new("Churn", "2%").delta(-0.4).invert(true);
        assert_eq!(churn.delta_color(), GOOD);
        let custom = Stat::new("Sales", "9").delta(1.0).delta_text("+$1.2k");
        assert_eq!(custom.delta_label(), "+$1.2k");
        assert_eq!(Stat::new("x", "y").delta_label(), "");
    }

    #[test]
    fn change_line_adds_height() {
        let Ok(text) = Text::load_default() else { return };
        let c = Constraints::loose(Size::new(800.0, 800.0));
        let bare = Stat::new("Revenue", "$45,231").layout(&text, Point::ZERO, c);
        let full = Stat::new("Revenue", "$45,231").delta(3.0).layout(&text, Point::ZERO, c);
        assert!(full.h > bare.h);
        assert!(bare.w >= MIN_W);
        let fixed = Stat::new("a", "b").width(300.0).layout(&text, Point::ZERO, c);
        assert_eq!(fixed.w, 300.0);
    }
}
