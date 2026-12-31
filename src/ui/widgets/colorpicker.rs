use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::{Canvas, Paint, Stops};
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::clipboard;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, DragFn, Input, Key, Widget, WidgetBase};

const PAD_X: f32 = 10.0;
const PAD_Y: f32 = 8.0;
/// Size of the chevron at the field's right edge.
const ICON: f32 = 12.0;
/// Space around the popup's content, and between it and the field.
const POPUP_PAD: f32 = 10.0;
/// Size of the saturation/value square.
const AREA_W: f32 = 220.0;
const AREA_H: f32 = 150.0;
/// Height of the hue and alpha bars.
const BAR: f32 = 14.0;
/// Space between the popup's rows.
const GAP: f32 = 10.0;
/// Size of one preset swatch, and the space between swatches.
const SWATCH: f32 = 18.0;
const SWATCH_GAP: f32 = 4.0;
/// Size of the squares in the checkerboard drawn behind see-through colors.
const CHECKER: f32 = 5.0;

type ChangeFn = Box<dyn FnMut(&ColorPicker, Color)>;

/// Presets shown under the picker unless `swatches` replaces them.
const DEFAULT_SWATCHES: [u32; 10] =
    [0xEF4444, 0xF97316, 0xEAB308, 0x22C55E, 0x14B8A6, 0x3B82F6, 0x8B5CF6, 0xEC4899, 0x737373, 0x000000];

/// A field showing a color that opens a picker below it: a
/// saturation/brightness square, a hue bar, an optional opacity bar and
/// preset swatches.
///
/// ```ignore
/// let tint = ColorPicker::new().color(Color::rgb(0x3B82F6)).alpha();
/// tint.on_change(|_, c| println!("tint {}", ColorPicker::hex(c, true)));
/// ```
///
/// Click it (or focus it and press Enter or Space) to open. While open,
/// the arrow keys move in the square (Shift for bigger steps), Page Up and
/// Page Down turn the hue, and typing a hex color (`#3b82f6`, `f80`, …)
/// then Enter picks it. Ctrl+C copies the color as hex, Ctrl+V pastes
/// one. Escape or a click outside closes it.
///
/// Cloning gives another handle to the same picker, not a copy.
#[derive(Clone)]
pub struct ColorPicker(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    /// Kept apart from the RGB color so hue survives grays and black.
    hue: Cell<f32>,
    sat: Cell<f32>,
    val: Cell<f32>,
    alpha: Cell<u8>,
    show_alpha: Cell<bool>,
    swatches: RefCell<Vec<Color>>,
    width: Cell<Option<f32>>,
    /// Hex typed while open, not yet applied.
    typed: RefCell<Option<String>>,
    on_change: RefCell<Option<ChangeFn>>,
    popup: Popup,
}

impl Default for ColorPicker {
    fn default() -> Self {
        Self::new()
    }
}

impl ColorPicker {
    /// Starts at the theme's accent color, opaque, with no opacity bar.
    pub fn new() -> Self {
        let inner = Rc::new_cyclic(|me: &Weak<Inner>| Inner {
            base: WidgetBase::default(),
            hue: Cell::new(0.0),
            sat: Cell::new(0.0),
            val: Cell::new(0.0),
            alpha: Cell::new(255),
            show_alpha: Cell::new(false),
            swatches: RefCell::new(DEFAULT_SWATCHES.iter().map(|&c| Color::rgb(c)).collect()),
            width: Cell::new(None),
            typed: RefCell::new(None),
            on_change: RefCell::new(None),
            popup: Popup(Rc::new(PopupInner {
                base: WidgetBase::default(),
                picker: me.clone(),
                area: Cell::default(),
                hue_bar: Cell::default(),
                alpha_bar: Cell::default(),
                swatch_rects: RefCell::new(Vec::new()),
                dragging: Cell::new(Part::None),
            })),
        });
        let picker = ColorPicker(inner);
        picker.store(theme::current().accent);
        picker
    }

    /// Start at `color`, without calling `on_change`.
    pub fn color(self, color: Color) -> Self {
        self.store(color);
        self
    }

    /// Show an opacity bar, and the alpha in the hex (`#RRGGBBAA`).
    pub fn alpha(self) -> Self {
        self.0.show_alpha.set(true);
        self
    }

    /// The presets under the picker (an empty list hides them).
    pub fn swatches(self, colors: impl IntoIterator<Item = Color>) -> Self {
        *self.0.swatches.borrow_mut() = colors.into_iter().collect();
        self
    }

    /// A fixed width, instead of fitting the hex.
    pub fn width(self, width: f32) -> Self {
        self.0.width.set(Some(width));
        self
    }

    /// The picked color. Without an opacity bar it is always opaque.
    pub fn get(&self) -> Color {
        let (r, g, b) = hsv_to_rgb(self.0.hue.get(), self.0.sat.get(), self.0.val.get());
        Color { r, g, b, a: self.0.alpha.get() }
    }

    /// Hue (0..360), saturation and value (0..=1) of the picked color.
    pub fn hsv(&self) -> (f32, f32, f32) {
        (self.0.hue.get(), self.0.sat.get(), self.0.val.get())
    }

    /// Pick `color`. Calls `on_change` if it changes.
    pub fn set_color(&self, color: Color) {
        let old = self.get();
        self.store(color);
        if self.get() != old {
            self.fire();
        }
    }

    /// Pick by hue (degrees, wraps), saturation and value (0..=1). Calls
    /// `on_change` if the color changes.
    pub fn set_hsv(&self, hue: f32, sat: f32, val: f32) {
        let old = self.get();
        self.0.hue.set(hue.rem_euclid(360.0));
        self.0.sat.set(sat.clamp(0.0, 1.0));
        self.0.val.set(val.clamp(0.0, 1.0));
        if self.get() != old {
            self.fire();
        }
    }

    /// Change the opacity (ignored without an opacity bar). Calls
    /// `on_change` if it changes.
    pub fn set_alpha(&self, alpha: u8) {
        if !self.0.show_alpha.get() || alpha == self.0.alpha.get() {
            return;
        }
        self.0.alpha.set(alpha);
        self.fire();
    }

    /// What to do when a color is picked. Gets this picker and the color.
    pub fn on_change(&self, f: impl FnMut(&ColorPicker, Color) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    /// The color as `#RRGGBB`, or `#RRGGBBAA` with `alpha`.
    pub fn hex(color: Color, alpha: bool) -> String {
        let rgb = format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b);
        if alpha {
            format!("{rgb}{:02X}", color.a)
        } else {
            rgb
        }
    }

    /// Read `#RGB`, `#RGBA`, `#RRGGBB` or `#RRGGBBAA` (the `#` is
    /// optional, case does not matter).
    pub fn parse_hex(s: &str) -> Option<Color> {
        let s = s.trim();
        let s = s.strip_prefix('#').unwrap_or(s);
        if !s.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let digit = |i: usize| u8::from_str_radix(&s[i..=i], 16).ok().map(|d| d * 17);
        let pair = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        let (r, g, b, a) = match s.len() {
            3 => (digit(0)?, digit(1)?, digit(2)?, 255),
            4 => (digit(0)?, digit(1)?, digit(2)?, digit(3)?),
            6 => (pair(0)?, pair(2)?, pair(4)?, 255),
            8 => (pair(0)?, pair(2)?, pair(4)?, pair(6)?),
            _ => return None,
        };
        Some(Color { r, g, b, a })
    }

    /// What the field shows: the color's hex.
    pub fn text(&self) -> String {
        Self::hex(self.get(), self.0.show_alpha.get())
    }

    /// Whether the picker is showing.
    pub fn is_open(&self) -> bool {
        self.find_window().is_some_and(|w| w.is_popup(self.0.popup.base()))
    }

    pub fn open(&self) {
        if let Some(window) = self.find_window() {
            self.0.typed.replace(None);
            window.open_popup(&self.0.popup);
        }
    }

    pub fn close(&self) {
        self.0.typed.replace(None);
        if self.is_open() {
            self.window().close_popup();
        }
    }

    /// Set the state from `color` without calling `on_change`. Keeps the
    /// hue when `color` has none (a gray), and saturation at black.
    fn store(&self, color: Color) {
        let (h, s, v) = rgb_to_hsv(color.r, color.g, color.b);
        if v > 0.0 && s > 0.0 {
            self.0.hue.set(h);
        }
        if v > 0.0 {
            self.0.sat.set(s);
        }
        self.0.val.set(v);
        self.0.alpha.set(if self.0.show_alpha.get() { color.a } else { 255 });
    }

    fn fire(&self) {
        // Take the handler out while it runs, so it may call `on_change` itself.
        let Some(mut f) = self.0.on_change.borrow_mut().take() else {
            return;
        };
        f(self, self.get());
        let mut slot = self.0.on_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// Apply the typed hex, if it is one. Returns whether it was.
    fn apply_typed(&self) -> bool {
        let typed = self.0.typed.borrow_mut().take();
        match typed.as_deref().and_then(Self::parse_hex) {
            Some(mut c) => {
                if !self.0.show_alpha.get() {
                    c.a = 255;
                }
                self.set_color(c);
                true
            }
            None => false,
        }
    }
}

impl Widget for ColorPicker {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let node = AccessNode::new(AccessRole::ColorField).value(self.text());
        Some(node.expanded(self.is_open()).clickable().editable())
    }

    fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
        let AccessAction::SetText(text) = action else { return false };
        let Some(color) = Self::parse_hex(text) else { return false };
        self.set_color(if self.0.show_alpha.get() { color } else { Color { a: 255, ..color } });
        true
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let t = theme::current();
        let line = text.line_height(t.font_size);
        let width = self.0.width.get().unwrap_or_else(|| {
            let widest = if self.0.show_alpha.get() { "#WWWWWWWW" } else { "#WWWWWW" };
            text.measure(widest, t.font_size).w + line + 4.0 * PAD_X + ICON
        });
        let size = constraints.constrain(Size::new(width, line + 2.0 * PAD_Y));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        let hover = input.mouse.is_some_and(|p| rect.contains(p));
        let (edge, width) = if self.has_focus() || self.is_open() {
            (t.accent, 1.5)
        } else if hover {
            (t.hover, 1.0)
        } else {
            (t.border, 1.0)
        };
        canvas.fill_rounded_rect(rect, t.radius, edge);
        canvas.fill_rounded_rect(rect.inset(width), t.radius - width, t.surface);

        let h = canvas.text().line_height(t.font_size);
        let swatch = Rect::new(Point::new(rect.x + PAD_X, rect.y + (rect.h - h) / 2.0), Size::new(h, h));
        paint_swatch(canvas, swatch, self.get(), (t.radius / 2.0).min(4.0), t.border);

        let text_x = swatch.x + swatch.w + PAD_X;
        let text_area = Rect::new(
            Point::new(text_x, rect.y),
            Size::new((rect.x + rect.w - 2.0 * PAD_X - ICON - text_x).max(0.0), rect.h),
        );
        let at = Point::new(text_area.x, rect.y + (rect.h - h) / 2.0);
        let label = self.text();
        canvas.with_clip(text_area, |canvas| canvas.draw_text(&label, at, t.font_size, t.text));

        let icon = Rect::new(
            Point::new(rect.x + rect.w - PAD_X - ICON, rect.y + (rect.h - ICON) / 2.0),
            Size::new(ICON, ICON),
        );
        icons::draw(canvas, Icon::ChevronDown, icon, t.text_dim);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if rect.contains(press) && rect.contains(release) {
            let this = self.clone();
            out.push(Box::new(move || {
                this.focus();
                if this.is_open() {
                    this.close();
                } else {
                    this.open();
                }
            }));
        }
    }

    fn key(&self, key: &Key) -> bool {
        let open = self.is_open();
        let big = crate::ui::modifiers::current().shift;
        let step = if big { 0.1 } else { 0.01 };
        let (hue, sat, val) = self.hsv();
        match key {
            Key::Copy => clipboard::set(self.text()),
            Key::Paste => {
                let Some(c) = clipboard::get().as_deref().and_then(Self::parse_hex) else {
                    return false;
                };
                let c = if self.0.show_alpha.get() { c } else { Color { a: 255, ..c } };
                self.set_color(c);
            }
            Key::Enter if open => {
                if self.0.typed.borrow().is_none() || self.apply_typed() {
                    self.close();
                }
            }
            Key::Enter => self.open(),
            Key::Text(s) if s == " " && !open => self.open(),
            Key::Text(s) if open => {
                let ok = s.chars().all(|c| c.is_ascii_hexdigit() || c == '#');
                if !ok {
                    return false;
                }
                let mut typed = self.0.typed.borrow_mut();
                let buf = typed.get_or_insert_with(String::new);
                for c in s.chars().filter(|c| c.is_ascii_hexdigit()) {
                    if buf.len() < 8 {
                        buf.push(c.to_ascii_uppercase());
                    }
                }
            }
            Key::Backspace if open && self.0.typed.borrow().is_some() => {
                let mut typed = self.0.typed.borrow_mut();
                if let Some(buf) = typed.as_mut() {
                    buf.pop();
                }
            }
            Key::Left if open => self.set_hsv(hue, sat - step, val),
            Key::Right if open => self.set_hsv(hue, sat + step, val),
            Key::Up if open => self.set_hsv(hue, sat, val + step),
            Key::Down if open => self.set_hsv(hue, sat, val - step),
            Key::PageUp if open => self.set_hsv(hue + if big { 30.0 } else { 5.0 }, sat, val),
            Key::PageDown if open => self.set_hsv(hue - if big { 30.0 } else { 5.0 }, sat, val),
            _ => return false,
        }
        true
    }

    fn blur(&self) {
        self.close();
    }

    fn focusable(&self) -> bool {
        true
    }
}

/// Which part of the popup a drag is moving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    None,
    Area,
    Hue,
    Alpha,
}

/// The open picker: lives in the window's popup layer, not in a container.
#[derive(Clone)]
struct Popup(Rc<PopupInner>);

struct PopupInner {
    base: WidgetBase,
    picker: Weak<Inner>,
    /// Where the parts were laid out.
    area: Cell<Rect>,
    hue_bar: Cell<Rect>,
    alpha_bar: Cell<Rect>,
    swatch_rects: RefCell<Vec<Rect>>,
    dragging: Cell<Part>,
}

impl Popup {
    fn picker(&self) -> Option<ColorPicker> {
        self.0.picker.upgrade().map(ColorPicker)
    }

    /// The part at `p`, if any. The bars count a few pixels around them,
    /// so the ends are easy to hit.
    fn part_at(&self, p: Point) -> Part {
        let grow = |r: Rect| Rect::new(Point::new(r.x - 4.0, r.y - 3.0), Size::new(r.w + 8.0, r.h + 6.0));
        if grow(self.0.area.get()).contains(p) {
            Part::Area
        } else if grow(self.0.hue_bar.get()).contains(p) {
            Part::Hue
        } else if self.0.alpha_bar.get().h > 0.0 && grow(self.0.alpha_bar.get()).contains(p) {
            Part::Alpha
        } else {
            Part::None
        }
    }

    /// Move `part` of `picker` to follow the pointer at `p`.
    fn apply(&self, picker: &ColorPicker, part: Part, p: Point) {
        let frac = |v: f32, start: f32, len: f32| {
            if len <= 0.0 {
                0.0
            } else {
                ((v - start) / len).clamp(0.0, 1.0)
            }
        };
        let (hue, sat, val) = picker.hsv();
        match part {
            Part::Area => {
                let r = self.0.area.get();
                let s = frac(p.x, r.x, r.w);
                let v = 1.0 - frac(p.y, r.y, r.h);
                picker.set_hsv(hue, s, v);
            }
            Part::Hue => {
                let r = self.0.hue_bar.get();
                // Stop just short of 360 so the far end stays red, not 0.
                let h = (frac(p.x, r.x, r.w) * 360.0).min(359.99);
                picker.set_hsv(h, sat, val);
            }
            Part::Alpha => {
                let r = self.0.alpha_bar.get();
                picker.set_alpha((frac(p.x, r.x, r.w) * 255.0).round() as u8);
            }
            Part::None => {}
        }
    }

    fn swatch_at(&self, p: Point) -> Option<usize> {
        self.0.swatch_rects.borrow().iter().position(|r| r.contains(p))
    }
}

impl Widget for Popup {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// The square is two sliders: how strong and how bright the color is.
    fn access_node(&self) -> Option<AccessNode> {
        let picker = self.picker()?;
        let (hue, sat, val) = picker.hsv();
        let slider = |name: &str, now: f32, max: f64, rect: Rect| {
            let now = f64::from(now).round();
            AccessNode::new(AccessRole::Slider).name(name).range(now, 0.0, max).step(1.0).rect(rect).adjustable()
        };
        let (area, hue_bar) = (self.0.area.get(), self.0.hue_bar.get());
        let mut node = AccessNode::new(AccessRole::Group)
            .name("Color")
            .part(0, slider("Saturation", sat * 100.0, 100.0, area))
            .part(1, slider("Brightness", val * 100.0, 100.0, area))
            .part(2, slider("Hue", hue, 359.0, hue_bar));
        if self.0.alpha_bar.get().h > 0.0 {
            let opacity = f32::from(picker.get().a) / 2.55;
            node.push_part(3, slider("Opacity", opacity, 100.0, self.0.alpha_bar.get()));
        }
        let now = picker.get();
        for (i, (color, rect)) in picker.0.swatches.borrow().iter().zip(self.0.swatch_rects.borrow().iter()).enumerate()
        {
            let swatch = AccessNode::new(AccessRole::Button)
                .name(ColorPicker::hex(*color, color.a < 255))
                .rect(*rect)
                .checked(*color == now)
                .clickable();
            node.push_part(16 + i as u64, swatch);
        }
        Some(node)
    }

    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        let (Some(picker), Some(part @ 0..=3)) = (self.picker(), part) else { return false };
        let (hue, sat, val) = picker.hsv();
        let now = match part {
            0 => sat * 100.0,
            1 => val * 100.0,
            2 => hue,
            _ => f32::from(picker.get().a) / 2.55,
        };
        let to = match action {
            AccessAction::Increment => now + 1.0,
            AccessAction::Decrement => now - 1.0,
            AccessAction::SetNumber(to) => *to as f32,
            _ => return false,
        };
        picker.0.typed.replace(None);
        match part {
            0 => picker.set_hsv(hue, to / 100.0, val),
            1 => picker.set_hsv(hue, sat, to / 100.0),
            2 => picker.set_hsv(to.clamp(0.0, 359.0), sat, val),
            _ => picker.set_alpha((to * 2.55).round().clamp(0.0, 255.0) as u8),
        }
        true
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// popup places itself under (or over) its picker within it.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let Some(picker) = self.picker().filter(|p| p.is_visible()) else {
            self.0.base.set_rect(Rect::default());
            return Size::default();
        };
        let t = theme::current();
        let line = text.line_height(t.font_size);
        let swatches = picker.0.swatches.borrow().len();
        let per_row = ((AREA_W + SWATCH_GAP) / (SWATCH + SWATCH_GAP)).floor().max(1.0) as usize;
        let swatch_rows = swatches.div_ceil(per_row);

        let mut h = AREA_H + GAP + BAR;
        if picker.0.show_alpha.get() {
            h += GAP + BAR;
        }
        // The preview and hex row.
        h += GAP + line.max(SWATCH + 6.0);
        if swatch_rows > 0 {
            h += GAP + swatch_rows as f32 * (SWATCH + SWATCH_GAP) - SWATCH_GAP;
        }
        let (w, h) = (AREA_W + 2.0 * POPUP_PAD, h + 2.0 * POPUP_PAD);

        let area = Rect::new(origin, constraints.max);
        let anchor = picker.rect();
        let below = area.y + area.h - (anchor.y + anchor.h) - POPUP_PAD;
        let above = anchor.y - area.y - POPUP_PAD;
        let y = if h <= below || below >= above { anchor.y + anchor.h + 6.0 } else { anchor.y - 6.0 - h };
        let x = anchor.x.min(area.x + area.w - w).max(area.x);
        let rect = Rect::new(Point::new(x, y), Size::new(w, h));
        self.0.base.set_rect(rect);

        let (left, mut top) = (x + POPUP_PAD, y + POPUP_PAD);
        self.0.area.set(Rect::new(Point::new(left, top), Size::new(AREA_W, AREA_H)));
        top += AREA_H + GAP;
        self.0.hue_bar.set(Rect::new(Point::new(left, top), Size::new(AREA_W, BAR)));
        top += BAR + GAP;
        if picker.0.show_alpha.get() {
            self.0.alpha_bar.set(Rect::new(Point::new(left, top), Size::new(AREA_W, BAR)));
            top += BAR + GAP;
        } else {
            self.0.alpha_bar.set(Rect::default());
        }
        top += line.max(SWATCH + 6.0) + GAP;
        let rects = (0..swatches)
            .map(|i| {
                let (col, row) = ((i % per_row) as f32, (i / per_row) as f32);
                Rect::new(
                    Point::new(left + col * (SWATCH + SWATCH_GAP), top + row * (SWATCH + SWATCH_GAP)),
                    Size::new(SWATCH, SWATCH),
                )
            })
            .collect();
        *self.0.swatch_rects.borrow_mut() = rects;
        Size::new(w, h)
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        let Some(picker) = self.picker() else { return };
        if rect.h <= 0.0 {
            return;
        }
        if input.pressed_at.is_none() {
            self.0.dragging.set(Part::None);
        }
        canvas.draw_shadow(rect, t.radius, t.popup_shadow);
        canvas.fill_rounded_rect(rect, t.radius, t.border);
        canvas.fill_rounded_rect(rect.inset(1.0), (t.radius - 1.0).max(0.0), t.surface);

        let (hue, sat, val) = picker.hsv();
        let color = picker.get();
        let radius = (t.radius / 2.0).min(4.0);

        // Saturation left to right, value bottom to top, at the current hue.
        let area = self.0.area.get();
        // The pure hue, washed toward white on the left, then darkened
        // toward black at the bottom: exactly HSV.
        let (r, g, b) = hsv_to_rgb(hue, 1.0, 1.0);
        canvas.fill_rounded_rect(area, radius, Color { r, g, b, a: 255 });
        let (left, right) = (area.origin(), Point::new(area.x + area.w, area.y));
        canvas.fill_rounded_rect(
            area,
            radius,
            Paint::linear(left, right, Color::rgb(0xFFFFFF), Color::rgba(0xFFFFFF, 0)),
        );
        let bottom = Point::new(area.x, area.y + area.h);
        canvas.fill_rounded_rect(
            area,
            radius,
            Paint::linear(left, bottom, Color::rgba(0x000000, 0), Color::rgb(0x000000)),
        );
        let at = Point::new(area.x + sat * area.w, area.y + (1.0 - val) * area.h);
        paint_handle(canvas, at, 7.0, Color { a: 255, ..color });

        let bar = self.0.hue_bar.get();
        let hues: Vec<Color> = (0..7)
            .map(|i| {
                let (r, g, b) = hsv_to_rgb(i as f32 * 60.0, 1.0, 1.0);
                Color { r, g, b, a: 255 }
            })
            .collect();
        let stops = Stops::even(&hues);
        let end = Point::new(bar.x + bar.w, bar.y);
        canvas.fill_rounded_rect(bar, BAR / 2.0, Paint::Linear { from: bar.origin(), to: end, stops });
        let (r, g, b) = hsv_to_rgb(hue, 1.0, 1.0);
        let at = Point::new(bar.x + hue / 360.0 * bar.w, bar.y + BAR / 2.0);
        paint_handle(canvas, at, BAR / 2.0 + 1.0, Color { r, g, b, a: 255 });

        let bar = self.0.alpha_bar.get();
        if bar.h > 0.0 {
            paint_checker(canvas, bar, BAR / 2.0);
            let end = Point::new(bar.x + bar.w, bar.y);
            let paint = Paint::linear(bar.origin(), end, Color { a: 0, ..color }, Color { a: 255, ..color });
            canvas.fill_rounded_rect(bar, BAR / 2.0, paint);
            let at = Point::new(bar.x + color.a as f32 / 255.0 * bar.w, bar.y + BAR / 2.0);
            paint_handle(canvas, at, BAR / 2.0 + 1.0, color);
        }

        // Preview and hex (or what is being typed).
        let line = canvas.text().line_height(t.font_size);
        let row_h = line.max(SWATCH + 6.0);
        let row_y = if bar.h > 0.0 { bar.y + BAR } else { self.0.hue_bar.get().y + BAR } + GAP;
        let preview = Rect::new(Point::new(area.x, row_y), Size::new(row_h * 1.6, row_h));
        paint_swatch(canvas, preview, color, radius, t.border);
        let (label, label_color) = match picker.0.typed.borrow().as_deref() {
            Some(typed) => {
                let valid = ColorPicker::parse_hex(typed).is_some();
                (format!("#{typed}_"), if valid { t.text } else { t.text_dim })
            }
            None => (picker.text(), t.text),
        };
        let at = Point::new(preview.x + preview.w + PAD_X, row_y + (row_h - line) / 2.0);
        canvas.draw_text(&label, at, t.font_size, label_color);
        // The RGB values at the right, when there is room for them.
        let label_end = at.x + canvas.text().measure(&label, t.font_size).w;
        let rgb = format!("{}, {}, {}", color.r, color.g, color.b);
        let rgb_x = area.x + area.w - canvas.text().measure(&rgb, t.font_size).w;
        if rgb_x >= label_end + PAD_X {
            canvas.draw_text(&rgb, Point::new(rgb_x, at.y), t.font_size, t.text_dim);
        }

        let swatches = picker.0.swatches.borrow();
        for (r, &c) in self.0.swatch_rects.borrow().iter().zip(swatches.iter()) {
            let hover = input.mouse.is_some_and(|p| r.contains(p));
            let selected = c == color || (c.a == 255 && Color { a: 255, ..color } == c && !picker.0.show_alpha.get());
            if selected || hover {
                let ring = Rect::new(Point::new(r.x - 2.0, r.y - 2.0), Size::new(r.w + 4.0, r.h + 4.0));
                canvas.fill_rounded_rect(ring, radius + 2.0, if selected { t.accent } else { t.hover });
                canvas.fill_rounded_rect(r.inset(-0.5), radius, t.surface);
            }
            paint_swatch(canvas, *r, c, radius, t.border);
        }
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        let part = self.part_at(at);
        if part == Part::None {
            return None;
        }
        let picker = self.picker()?;
        picker.0.typed.replace(None);
        self.0.dragging.set(part);
        self.apply(&picker, part, at);
        let popup = self.clone();
        Some(Box::new(move |p| {
            if let Some(picker) = popup.picker() {
                popup.apply(&picker, part, p);
            }
        }))
    }

    fn click(&self, _press: Point, release: Point, out: &mut Vec<Action>) {
        let Some(picker) = self.picker() else { return };
        let swatch = self.swatch_at(release);
        let picker2 = picker.clone();
        out.push(Box::new(move || {
            // Keep keys going to the picker, not lost with the popup.
            picker2.focus();
            if let Some(i) = swatch {
                let c = picker2.0.swatches.borrow().get(i).copied();
                if let Some(c) = c {
                    picker2.0.typed.replace(None);
                    picker2.set_color(c);
                }
            }
        }));
    }
}

/// A filled `color` square with a thin edge, over a checkerboard when it
/// is see-through.
fn paint_swatch(canvas: &mut Canvas, r: Rect, color: Color, radius: f32, edge: Color) {
    canvas.fill_rounded_rect(r, radius, edge);
    let inner = r.inset(1.0);
    let radius = (radius - 1.0).max(0.0);
    if color.a < 255 {
        paint_checker(canvas, inner, radius);
    }
    canvas.fill_rounded_rect(inner, radius, color);
}

fn paint_checker(canvas: &mut Canvas, r: Rect, radius: f32) {
    let paint = Paint::Checker { origin: r.origin(), cell: CHECKER, a: Color::rgb(0xFFFFFF), b: Color::rgb(0xCCCCCC) };
    canvas.fill_rounded_rect(r, radius, paint);
}

/// A round handle at `at`: white ring, dark outline, filled with `fill`.
fn paint_handle(canvas: &mut Canvas, at: Point, radius: f32, fill: Color) {
    let disc = |canvas: &mut Canvas, r: f32, c: Color| {
        let rect = Rect::new(Point::new(at.x - r, at.y - r), Size::new(2.0 * r, 2.0 * r));
        canvas.fill_rounded_rect(rect, r, c);
    };
    disc(canvas, radius + 1.0, Color::rgba(0x000000, 90));
    disc(canvas, radius, Color::rgb(0xFFFFFF));
    disc(canvas, radius - 2.5, fill);
}

/// Hue in degrees (wraps), saturation and value 0..=1, to 8-bit RGB.
pub(crate) fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let to = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (to(r), to(g), to(b))
}

/// 8-bit RGB to hue (0..360), saturation and value (0..=1).
pub(crate) fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::{hsv_to_rgb, rgb_to_hsv};
    use crate::prelude::*;

    #[test]
    fn hsv_round_trips() {
        for hex in [0xFF0000, 0x00FF00, 0x0000FF, 0x3B82F6, 0xEAB308, 0x808080, 0x000000, 0xFFFFFF] {
            let c = Color::rgb(hex);
            let (h, s, v) = rgb_to_hsv(c.r, c.g, c.b);
            assert_eq!(hsv_to_rgb(h, s, v), (c.r, c.g, c.b), "{hex:06X}");
        }
        assert_eq!(hsv_to_rgb(360.0, 1.0, 1.0), (255, 0, 0));
    }

    #[test]
    fn parses_and_writes_hex() {
        assert_eq!(ColorPicker::parse_hex("#3b82f6"), Some(Color::rgb(0x3B82F6)));
        assert_eq!(ColorPicker::parse_hex("f80"), Some(Color::rgb(0xFF8800)));
        assert_eq!(ColorPicker::parse_hex("#f808"), Some(Color::rgba(0xFF8800, 0x88)));
        assert_eq!(ColorPicker::parse_hex("11223344"), Some(Color::rgba(0x112233, 0x44)));
        assert_eq!(ColorPicker::parse_hex("#12345"), None);
        assert_eq!(ColorPicker::parse_hex("#zzz"), None);
        assert_eq!(ColorPicker::parse_hex("#ééé"), None);
        assert_eq!(ColorPicker::hex(Color::rgba(0x0A0B0C, 0x80), true), "#0A0B0C80");
        assert_eq!(ColorPicker::hex(Color::rgba(0x0A0B0C, 0x80), false), "#0A0B0C");
    }

    #[test]
    fn keeps_hue_through_grays_and_drops_alpha_unless_asked() {
        let p = ColorPicker::new().color(Color::rgb(0x00FF00));
        p.set_color(Color::rgb(0x000000));
        assert_eq!(p.hsv().0, 120.0);
        p.set_hsv(p.hsv().0, 1.0, 1.0);
        assert_eq!(p.get(), Color::rgb(0x00FF00));

        p.set_color(Color::rgba(0xFF0000, 10));
        assert_eq!(p.get().a, 255);
        let a = ColorPicker::new().alpha().color(Color::rgba(0xFF0000, 10));
        assert_eq!(a.get(), Color::rgba(0xFF0000, 10));
        assert_eq!(a.text(), "#FF00000A");
    }

    #[test]
    fn typing_hex_and_dragging_pick_colors() {
        let window = Window::new("test");
        let picker = ColorPicker::new().color(Color::rgb(0xFF0000));
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        picker.on_change(move |_, c| s.borrow_mut().push(c));
        window.add(&picker);

        picker.focus();
        window.dispatch_key(&Key::Enter);
        assert!(picker.is_open());
        for k in ["#", "00", "f", "fff"] {
            window.dispatch_key(&Key::Text(k.into()));
        }
        window.dispatch_key(&Key::Enter);
        assert_eq!(picker.get(), Color::rgb(0x00FFFF));
        assert!(!picker.is_open());

        picker.open();
        let popup = &picker.0.popup;
        let Ok(text) = Text::load_default() else { return };
        popup.layout(&text, Point::ZERO, Constraints::loose(Size::new(800.0, 600.0)));
        // Top-right of the square: full saturation and value, same hue.
        let area = popup.0.area.get();
        let mut drag = popup.drag_start(Point::new(area.x + area.w, area.y)).unwrap();
        assert_eq!(picker.get(), Color::rgb(0x00FFFF));
        drag(Point::new(area.x - 50.0, area.y + area.h + 50.0)); // clamped: black
        assert_eq!(picker.get(), Color::rgb(0x000000));
        // Hue bar's start is red; the square's spot (black) stays.
        let bar = popup.0.hue_bar.get();
        let _ = popup.drag_start(Point::new(bar.x, bar.y + 2.0)).unwrap();
        assert_eq!(picker.hsv().0, 0.0);

        // Clicking a swatch picks it.
        let first = popup.0.swatch_rects.borrow()[0];
        let at = Point::new(first.x + 2.0, first.y + 2.0);
        let mut out = Vec::new();
        popup.click(at, at, &mut out);
        out.into_iter().for_each(|a| a());
        assert_eq!(picker.get(), Color::rgb(super::DEFAULT_SWATCHES[0]));
        assert_eq!(seen.borrow().first(), Some(&Color::rgb(0x00FFFF)));
    }
}
