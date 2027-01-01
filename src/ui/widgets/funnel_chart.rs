use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Sizing, Widget, WidgetBase};

use super::chart_kit::{
    fade, fill_polygon, paint_tip, palette, percent, pick_size, plain_format, rect, small_font, text_on, Format, PAD,
};

/// Size used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL: Size = Size::new(480.0, 260.0);
/// Space between a stage's bar and the next one's (filled by the joint).
const JOINT: f32 = 10.0;
/// Space between the name column, the bars and the value column.
const COLUMN_GAP: f32 = 12.0;
/// Narrowest a bar of a non-zero stage gets.
const MIN_BAR: f32 = 4.0;

type ClickFn = Box<dyn FnMut(&FunnelChart, usize, &str)>;

#[derive(Clone, Debug, PartialEq)]
struct Stage {
    name: String,
    value: f32,
    color: Option<Color>,
}

/// Steps of a process, each a centered bar as wide as its value, joined
/// to the next: how many people get from one step to the next, e.g.
/// visits, sign-ups, purchases. Names sit on the left, values and the share
/// of the first stage on the right; hovering a stage also shows how many
/// of the stage before made it.
///
/// ```ignore
/// let funnel = FunnelChart::new()
///     .stage("Visited", 12000.0)
///     .stage("Signed up", 3400.0)
///     .stage("Purchased", 860.0);
/// ```
///
/// Width and height: `Sizing::Fill` (default), `Sizing::Fixed(px)`, or
/// `Sizing::Fit` (480 x 260).
///
/// Cloning gives another handle to the same chart, not a copy.
#[derive(Clone)]
pub struct FunnelChart(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    stages: RefCell<Vec<Stage>>,
    color: Cell<Option<Color>>,
    colorful: Cell<bool>,
    format: RefCell<Format>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    on_click: RefCell<Option<ClickFn>>,
}

impl Default for FunnelChart {
    fn default() -> Self {
        Self::new()
    }
}

/// Where the bars go.
struct Frame {
    /// The middle of the bars, and the widest a bar can be.
    center_x: f32,
    room: f32,
    top: f32,
    row_h: f32,
    /// Left edge of the value column.
    value_x: f32,
    /// The largest value (the full width).
    max: f32,
}

impl Frame {
    /// Width of the bar for `value`.
    fn bar_w(&self, value: f32) -> f32 {
        if !(value.is_finite() && value > 0.0 && self.max > 0.0) {
            return 0.0;
        }
        (self.room * value / self.max).max(MIN_BAR)
    }

    fn bar(&self, i: usize, value: f32) -> Rect {
        let w = self.bar_w(value);
        rect(self.center_x - w / 2.0, self.top + i as f32 * self.row_h, w, self.row_h - JOINT)
    }

    /// The row at height `y`, if any.
    fn row_at(&self, y: f32, rows: usize) -> Option<usize> {
        let i = ((y - self.top) / self.row_h).floor();
        (i >= 0.0 && (i as usize) < rows).then_some(i as usize)
    }
}

impl FunnelChart {
    pub fn new() -> Self {
        FunnelChart(Rc::new(Inner {
            base: WidgetBase::default(),
            stages: RefCell::new(Vec::new()),
            color: Cell::new(None),
            colorful: Cell::new(false),
            format: RefCell::new(plain_format()),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            on_click: RefCell::new(None),
        }))
    }

    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    pub fn height(self, sizing: Sizing) -> Self {
        self.0.height.set(sizing);
        self
    }

    /// Add a stage, for building. Stages go top to bottom in the order added.
    pub fn stage(self, name: impl Into<String>, value: f32) -> Self {
        self.add_stage(name, value, None);
        self
    }

    /// Add a stage with its own color.
    pub fn stage_colored(self, name: impl Into<String>, value: f32, color: Color) -> Self {
        self.add_stage(name, value, Some(color));
        self
    }

    /// Color of every stage without its own (default: the theme accent).
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// Give each stage the next palette color instead of one color
    /// (default false).
    pub fn colorful(self, on: bool) -> Self {
        self.0.colorful.set(on);
        self
    }

    /// How values are written, e.g. `|v| format!("{v:.0} users")`.
    pub fn format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        *self.0.format.borrow_mut() = Rc::new(f);
        self
    }

    /// What to do when a stage is clicked. The function gets this chart,
    /// the stage's index and its name.
    pub fn on_click(&self, f: impl FnMut(&FunnelChart, usize, &str) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    pub fn add_stage(&self, name: impl Into<String>, value: f32, color: Option<Color>) {
        self.0.stages.borrow_mut().push(Stage { name: name.into(), value, color });
    }

    /// Replace every stage, e.g. with fresh data.
    pub fn set_stages<S: Into<String>>(&self, stages: impl IntoIterator<Item = (S, f32)>) {
        *self.0.stages.borrow_mut() =
            stages.into_iter().map(|(name, value)| Stage { name: name.into(), value, color: None }).collect();
    }

    fn color_of(&self, i: usize, stage: &Stage) -> Color {
        stage.color.unwrap_or_else(|| {
            if self.0.colorful.get() {
                palette(i)
            } else {
                self.0.color.get().unwrap_or(theme::current().accent)
            }
        })
    }

    /// The text in the value column: the value and its share of the first stage.
    fn value_text(&self, i: usize) -> String {
        let stages = self.0.stages.borrow();
        let format = self.0.format.borrow();
        let first = stages.first().map_or(0.0, |s| s.value);
        let v = stages[i].value;
        if i == 0 {
            format(v)
        } else {
            format!("{}  {}", format(v), percent(v.max(0.0), first))
        }
    }

    fn frame(&self, text: &Text) -> Frame {
        let r = self.rect();
        let font = theme::current().font_size;
        let stages = self.0.stages.borrow();
        let n = stages.len();
        let name_w = stages.iter().map(|s| text.measure(&s.name, font).w).fold(0.0, f32::max);
        drop(stages);
        let value_w = (0..n).map(|i| text.measure(&self.value_text(i), small_font()).w).fold(0.0, f32::max);
        let left = r.x + PAD + name_w + COLUMN_GAP;
        let right = r.x + r.w - PAD - value_w - COLUMN_GAP;
        let room = (right - left).max(1.0);
        let row_h = ((r.h - 2.0 * PAD + JOINT) / n.max(1) as f32).max(JOINT + 4.0);
        let max = self.0.stages.borrow().iter().map(|s| s.value).filter(|v| v.is_finite()).fold(0.0, f32::max);
        Frame { center_x: left + room / 2.0, room, top: r.y + PAD, row_h, value_x: right + COLUMN_GAP, max }
    }

    fn fire_click(&self, i: usize) {
        let Some(mut f) = self.0.on_click.borrow_mut().take() else { return };
        let name = self.0.stages.borrow().get(i).map(|s| s.name.clone()).unwrap_or_default();
        f(self, i, &name);
        let mut slot = self.0.on_click.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    fn row_at(&self, p: Point) -> Option<usize> {
        if !self.rect().contains(p) {
            return None;
        }
        let f = self.frame_cached()?;
        f.row_at(p.y, self.0.stages.borrow().len())
    }

    /// The frame from the size alone, for clicks (no text measuring needed
    /// for the rows).
    fn frame_cached(&self) -> Option<Frame> {
        let r = self.rect();
        let n = self.0.stages.borrow().len();
        (n > 0).then(|| Frame {
            center_x: 0.0,
            room: 0.0,
            top: r.y + PAD,
            row_h: ((r.h - 2.0 * PAD + JOINT) / n as f32).max(JOINT + 4.0),
            value_x: 0.0,
            max: 0.0,
        })
    }
}

impl Widget for FunnelChart {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let stages = self.0.stages.borrow();
        let r = self.rect();
        let mut node = AccessNode::new(AccessRole::List).name("Funnel chart");
        let row_h = self.frame_cached().map_or(0.0, |f| f.row_h);
        for (i, stage) in stages.iter().enumerate() {
            let mut part = AccessNode::new(AccessRole::ListItem)
                .name(&stage.name)
                .value(self.value_text(i))
                .rect(rect(r.x, r.y + PAD + i as f32 * row_h, r.w, (row_h - JOINT).max(1.0)))
                .position(i, stages.len());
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

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = pick_size(self.0.width.get(), self.0.height.get(), constraints, NATURAL);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        let f = self.frame(canvas.text());
        let stages = self.0.stages.borrow().clone();
        let hovered = input.mouse.filter(|m| self.rect().contains(*m)).and_then(|m| f.row_at(m.y, stages.len()));
        let text = canvas.text();
        let font = theme.font_size;
        let small = small_font();
        let (lh, slh) = (text.line_height(font), text.line_height(small));
        canvas.with_clip(self.rect(), |canvas| {
            for (i, s) in stages.iter().enumerate() {
                let color = self.color_of(i, s);
                let color = if hovered.is_some_and(|h| h != i) { fade(color, 0.6) } else { color };
                let bar = f.bar(i, s.value);
                // The joint down to the next bar, a see-through trapezoid.
                if let Some(next) = stages.get(i + 1) {
                    let below = f.bar(i + 1, next.value);
                    let y0 = bar.y + bar.h;
                    let corners = [
                        Point::new(bar.x, y0),
                        Point::new(bar.x + bar.w, y0),
                        Point::new(below.x + below.w, below.y),
                        Point::new(below.x, below.y),
                    ];
                    fill_polygon(canvas, &corners, fade(color, 0.22));
                }
                canvas.fill_rounded_rect(bar, 3.0_f32.min(bar.h / 2.0), color);

                let mid = bar.y + bar.h / 2.0;
                let name_w = text.measure(&s.name, font).w;
                let name_c = if hovered == Some(i) { theme.text } else { theme.text_dim };
                let name_x = f.center_x - f.room / 2.0 - COLUMN_GAP - name_w;
                canvas.draw_text(&s.name, Point::new(name_x, mid - lh / 2.0), font, name_c);
                canvas.draw_text(&self.value_text(i), Point::new(f.value_x, mid - slh / 2.0), small, theme.text);
                // The value on the bar too, when it fits.
                let inner = (self.0.format.borrow())(s.value);
                let iw = text.measure(&inner, small).w;
                if iw + 8.0 <= bar.w && slh <= bar.h {
                    let at = Point::new(f.center_x - iw / 2.0, mid - slh / 2.0);
                    canvas.draw_text(&inner, at, small, text_on(color));
                }
            }
            if let (Some(i), Some(mouse)) = (hovered, input.mouse) {
                let s = &stages[i];
                let format = self.0.format.borrow().clone();
                let mut rows = vec![(Some(self.color_of(i, s)), format!("{}: {}", s.name, format(s.value)))];
                if let Some(first) = stages.first().filter(|_| i > 0) {
                    rows.push((None, format!("{} of {}", percent(s.value.max(0.0), first.value), first.name)));
                    let prev = &stages[i - 1];
                    rows.push((None, format!("{} of {}", percent(s.value.max(0.0), prev.value), prev.name)));
                }
                paint_tip(canvas, self.rect(), mouse, &rows);
            }
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if self.0.on_click.borrow().is_none() {
            return;
        }
        if let (Some(i), true) = (self.row_at(release), self.row_at(press) == self.row_at(release)) {
            let funnel = self.clone();
            out.push(Box::new(move || funnel.fire_click(i)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_are_as_wide_as_their_value() {
        let f = Frame { center_x: 100.0, room: 200.0, top: 0.0, row_h: 40.0, value_x: 0.0, max: 1000.0 };
        assert_eq!(f.bar(0, 1000.0), rect(0.0, 0.0, 200.0, 40.0 - JOINT));
        assert_eq!(f.bar(1, 500.0), rect(50.0, 40.0, 100.0, 40.0 - JOINT));
        assert_eq!(f.bar_w(1.0), MIN_BAR);
        assert_eq!(f.bar_w(0.0), 0.0);
        assert_eq!(f.row_at(85.0, 3), Some(2));
        assert_eq!(f.row_at(125.0, 3), None);
    }

    #[test]
    fn values_show_their_share_of_the_first_stage() {
        let funnel = FunnelChart::new().stage("a", 200.0).stage("b", 50.0);
        assert_eq!(funnel.value_text(0), "200");
        assert_eq!(funnel.value_text(1), "50  25%");
    }
}
