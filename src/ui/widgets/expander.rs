use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::animation::FrameClock;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::container::{Children, Container};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{
    paint_with_badge, Action, Constraints, Cursor, DragFn, Input, Key, Sizing, Widget, WidgetBase,
};
use crate::ui::widgets::panel::stroke_rounded_rect;

type ToggleFn = Box<dyn FnMut(&Expander, bool)>;

/// Room above and below the title in the header.
const HEADER_PAD_Y: f32 = 8.0;
/// Room left of the chevron and right of the title.
const HEADER_PAD_X: f32 = 10.0;
const ICON: f32 = 14.0;
const ICON_GAP: f32 = 8.0;
/// How long opening or closing takes.
const DURATION: Duration = Duration::from_millis(180);

/// A header with a title that shows or hides one child below it when
/// clicked (like WinUI's `Expander` or HTML's `<details>`). Opening and
/// closing slide; turn that off with `animated(false)`.
///
/// ```ignore
/// let more = Expander::new("Advanced options", &options).expanded(false);
/// more.on_toggle(|_, open| println!("open: {open}"));
/// ```
///
/// It can be focused with Tab; Enter or Space then opens or closes it.
/// `bordered(false)` drops the box around header and content. The width
/// is set with `width`: `Fit` (header or content, whichever is wider; the
/// default), `Fill` or `Fixed(px)`.
///
/// Cloning gives another handle to the same expander, not a copy.
#[derive(Clone)]
pub struct Expander(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    children: Children,
    title: RefCell<String>,
    icon: Cell<Option<Icon>>,
    expanded: Cell<bool>,
    animated: Cell<bool>,
    bordered: Cell<bool>,
    width: Cell<Sizing>,
    /// `None`: the theme's padding.
    padding: Cell<Option<f32>>,
    /// When the last open/close started, and how open it was then (0..=1).
    animation: Cell<Option<(Instant, f32)>>,
    on_toggle: RefCell<Option<ToggleFn>>,
    // From the last layout:
    header: Cell<Rect>,
    /// The part of the content shown (while sliding, less than all of it).
    shown: Cell<Rect>,
}

impl Expander {
    /// Closed, with `title` in the header and `content` below it.
    pub fn new(title: impl Into<String>, content: &dyn Widget) -> Self {
        let expander = Expander(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            title: RefCell::new(title.into()),
            icon: Cell::new(None),
            expanded: Cell::new(false),
            animated: Cell::new(true),
            bordered: Cell::new(true),
            width: Cell::new(Sizing::Fit),
            padding: Cell::new(None),
            animation: Cell::new(None),
            on_toggle: RefCell::new(None),
            header: Cell::new(Rect::default()),
            shown: Cell::new(Rect::default()),
        }));
        expander.0.children.add(content);
        expander
    }

    /// Start open or closed (default closed), without animating.
    pub fn expanded(self, open: bool) -> Self {
        self.0.expanded.set(open);
        self.0.animation.set(None);
        self
    }

    /// An icon before the title.
    pub fn icon(self, icon: Icon) -> Self {
        self.0.icon.set(Some(icon));
        self
    }

    /// Slide open and closed (default true).
    pub fn animated(self, on: bool) -> Self {
        self.0.animated.set(on);
        self
    }

    /// Draw a box around the header and content (default true).
    pub fn bordered(self, on: bool) -> Self {
        self.0.bordered.set(on);
        self
    }

    /// How wide the expander is (default `Sizing::Fit`).
    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    /// Room around the content (default: the theme's padding).
    pub fn padding(self, padding: f32) -> Self {
        self.0.padding.set(Some(padding.max(0.0)));
        self
    }

    pub fn set_title(&self, title: impl Into<String>) {
        *self.0.title.borrow_mut() = title.into();
    }

    pub fn title(&self) -> String {
        self.0.title.borrow().clone()
    }

    /// Whether it is open (or opening).
    pub fn is_expanded(&self) -> bool {
        self.0.expanded.get()
    }

    /// Open or close it, calling `on_toggle` if that changes anything.
    pub fn set_expanded(&self, open: bool) {
        if open == self.0.expanded.get() {
            return;
        }
        if self.0.animated.get() {
            let from = self.openness();
            self.0.animation.set(Some((crate::ui::animation::now(), from)));
            request_frame();
        }
        self.0.expanded.set(open);
        let f = self.0.on_toggle.borrow_mut().take();
        if let Some(mut f) = f {
            f(self, open);
            let mut slot = self.0.on_toggle.borrow_mut();
            if slot.is_none() {
                *slot = Some(f);
            }
        }
    }

    pub fn toggle(&self) {
        self.set_expanded(!self.is_expanded());
    }

    /// Run `f` with the new state whenever it opens or closes.
    pub fn on_toggle(&self, f: impl FnMut(&Expander, bool) + 'static) {
        *self.0.on_toggle.borrow_mut() = Some(Box::new(f));
    }

    /// How open it is right now: 0 closed, 1 open, between while sliding.
    fn openness(&self) -> f32 {
        let target = if self.0.expanded.get() { 1.0 } else { 0.0 };
        let Some((start, from)) = self.0.animation.get() else {
            return target;
        };
        let t = start.frame_elapsed().as_secs_f32() / DURATION.as_secs_f32();
        if t >= 1.0 {
            self.0.animation.set(None);
            return target;
        }
        request_frame();
        // Cover the remaining distance in the time left, eased.
        from + (target - from) * ease_out(t)
    }

    fn padding_now(&self) -> f32 {
        self.0.padding.get().unwrap_or(theme::current().padding)
    }

    /// The content, if it is still there.
    fn content(&self) -> Option<Box<dyn Widget>> {
        let mut found = None;
        self.0.children.for_each(|c| {
            if found.is_none() {
                found = Some(c.clone_box());
            }
        });
        found
    }
}

impl Widget for Expander {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let header = AccessNode::new(AccessRole::Button)
            .name(self.title())
            .rect(self.0.header.get())
            .expanded(self.is_expanded())
            .active(true)
            .focusable()
            .clickable();
        // Closed, the content is laid out all the same.
        let mut node = AccessNode::new(AccessRole::Group).part(0, header).only();
        if let Some(content) = self.content().filter(|_| self.is_expanded()) {
            node.push_widget(content.as_ref());
        }
        Some(node)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let t = theme::current();
        let max = constraints.max;
        let p = self.padding_now();
        let title = text.measure(&self.0.title.borrow(), t.font_size);
        let icon = if self.0.icon.get().is_some() { ICON + ICON_GAP } else { 0.0 };
        let header_w = HEADER_PAD_X * 2.0 + ICON + ICON_GAP + icon + title.w;
        let header_h = (text.line_height(t.font_size) + 2.0 * HEADER_PAD_Y).round();

        let own_w = match self.0.width.get() {
            Sizing::Fixed(v) => Some(v),
            Sizing::Fill if max.w.is_finite() => Some(max.w),
            _ => None,
        };
        let room_w = own_w.unwrap_or(max.w);
        let open = self.openness();

        // The content, measured below the header even when closed, so its
        // height is known when sliding.
        let content_at = Point::new(origin.x + p, origin.y + header_h + p);
        let room = Size::new((room_w - 2.0 * p).max(0.0), f32::INFINITY);
        let content = self
            .content()
            .filter(|c| c.is_visible())
            .map(|c| c.layout(text, content_at, Constraints::loose(room)))
            .unwrap_or_default();

        let w = own_w.unwrap_or(header_w.max(content.w + 2.0 * p)).min(room_w);
        let full = content.h + 2.0 * p;
        let body = (full * open).round();
        let size = constraints.constrain(Size::new(w, header_h + body));
        self.0.base.set_rect(Rect::new(origin, size));
        self.0.header.set(Rect::new(origin, Size::new(size.w, header_h)));
        self.0
            .shown
            .set(Rect::new(Point::new(origin.x, origin.y + header_h), Size::new(size.w, (size.h - header_h).max(0.0))));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let (r, header) = (self.rect(), self.0.header.get());
        let hovered = input.mouse.is_some_and(|m| header.contains(m));
        let bordered = self.0.bordered.get();
        if hovered {
            let radius = if bordered { t.radius } else { t.radius.min(header.h / 2.0) };
            canvas.fill_rounded_rect(header, radius, t.hover);
        }
        if self.has_focus() {
            stroke_rounded_rect(canvas, header.inset(1.0), t.radius, 2.0, t.accent);
        }

        let mut x = header.x + HEADER_PAD_X;
        let icon_y = header.y + (header.h - ICON) / 2.0;
        let chevron = if self.openness() > 0.5 { Icon::ChevronDown } else { Icon::ChevronRight };
        icons::draw(canvas, chevron, Rect::new(Point::new(x, icon_y), Size::new(ICON, ICON)), t.text_dim);
        x += ICON + ICON_GAP;
        if let Some(icon) = self.0.icon.get() {
            icons::draw(canvas, icon, Rect::new(Point::new(x, icon_y), Size::new(ICON, ICON)), t.text);
            x += ICON + ICON_GAP;
        }
        let ty = header.y + HEADER_PAD_Y;
        canvas.with_clip(header, |canvas| {
            canvas.draw_text(&self.0.title.borrow(), Point::new(x, ty), t.font_size, t.text);
        });

        let shown = self.0.shown.get();
        if shown.h > 0.0 {
            if let Some(content) = self.content().filter(|c| c.is_visible()) {
                // Parts not slid into view yet must not look hovered.
                let mut inside = *input;
                if !inside.mouse.is_some_and(|m| shown.contains(m)) {
                    inside.mouse = None;
                }
                canvas.with_clip(shown, |canvas| paint_with_badge(content.as_ref(), canvas, &inside));
            }
            if bordered {
                let line = Rect::new(Point::new(r.x, shown.y), Size::new(r.w, 1.0));
                canvas.fill_rect(line, t.border);
            }
        }
        if bordered {
            stroke_rounded_rect(canvas, r, t.radius, 1.0, t.border);
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let header = self.0.header.get();
        if header.contains(press) && header.contains(release) {
            let me = self.clone();
            out.push(Box::new(move || me.toggle()));
            return;
        }
        let shown = self.0.shown.get();
        if self.is_expanded() && shown.contains(press) && shown.contains(release) {
            self.0.children.click(press, release, out);
        }
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if self.is_expanded() && self.0.shown.get().contains(at) {
            return self.0.children.drag_start(at);
        }
        None
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        if self.is_expanded() && self.0.shown.get().contains(at) {
            return self.0.children.cursor_at(at);
        }
        None
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.is_expanded() && self.0.shown.get().contains(at) && self.0.children.scroll(at, delta)
    }

    /// Enter or Space opens or closes it.
    fn key(&self, key: &Key) -> bool {
        let press = matches!(key, Key::Enter) || *key == Key::Text(" ".into());
        if press {
            self.toggle();
        }
        press
    }

    fn focusable(&self) -> bool {
        true
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Container for Expander {
    fn children(&self) -> &Children {
        &self.0.children
    }
}
