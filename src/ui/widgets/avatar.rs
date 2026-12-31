use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::bitmap::Bitmap;
use crate::render::canvas::{Canvas, ImageStyle};
use crate::render::clusters;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::theme;
use crate::ui::widget::{Action, Align, Constraints, Input, Widget, WidgetBase};
use crate::ui::widgets::display_kit;
use crate::ui::widgets::image::{fit_rect, ImageFit};
use crate::ui::widgets::Image;

/// Default avatar diameter.
const SIZE: f32 = 40.0;
/// Initials size, as a share of the avatar's size.
const INITIALS_SCALE: f32 = 0.4;
/// Status dot diameter, as a share of the avatar's size.
const STATUS_SCALE: f32 = 0.28;
/// Background colors picked from the name for avatars without a picture.
const PALETTE: [u32; 8] = [0x4F7DF3, 0x8957E5, 0x2DA44E, 0xD1612B, 0xBF3989, 0x1B7C83, 0xB08800, 0x6E7781];

/// The outline of an avatar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AvatarShape {
    #[default]
    Circle,
    /// A square with corners rounded by a quarter of its size.
    Rounded,
    Square,
}

/// A presence dot in an avatar's bottom-right corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AvatarStatus {
    #[default]
    None,
    Online,
    Away,
    Busy,
    Offline,
}

impl AvatarStatus {
    fn color(self) -> Option<Color> {
        match self {
            AvatarStatus::None => None,
            AvatarStatus::Online => Some(Color::rgb(0x3FB950)),
            AvatarStatus::Away => Some(Color::rgb(0xD29922)),
            AvatarStatus::Busy => Some(Color::rgb(0xF85149)),
            AvatarStatus::Offline => Some(Color::rgb(0x8B8F99)),
        }
    }
}

/// The node of an avatar.
fn access(avatar: &Avatar) -> AccessNode {
    let click = avatar.0.on_click.borrow().is_some();
    let status = avatar.get_status();
    let mut node = AccessNode::new(if click { AccessRole::Button } else { AccessRole::Image })
        .name(avatar.name())
        .description(if status == AvatarStatus::None { String::new() } else { format!("{status:?}") });
    node.clickable = click;
    node
}

/// The initials for `name`: the first letters of its first and last
/// words, upper-cased ("Ada Lovelace" is "AL", "plato" is "P").
pub(crate) fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let first = |w: &str| clusters::first(w).to_uppercase();
    match words.as_slice() {
        [] => "?".to_string(),
        [one] => first(one),
        [a, .., b] => first(a) + &first(b),
    }
}

/// A color for `name` from a fixed palette; the same name always gets
/// the same color.
pub(crate) fn name_color(name: &str) -> Color {
    // FNV-1a: tiny and stable.
    let mut h: u32 = 0x811C9DC5;
    for b in name.bytes() {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    Color::rgb(PALETTE[h as usize % PALETTE.len()])
}

type ClickFn = Box<dyn FnMut(&Avatar)>;

/// A person's picture, or their initials on a color picked from their
/// name when there is no picture. Round by default; can show a presence
/// dot and a ring.
///
/// ```ignore
/// let ada = Avatar::new("Ada Lovelace");                // "AL" on a color
/// let alan = Avatar::new("Alan Turing").image(&Image::load("alan.png")?)
///     .size(56.0)
///     .status(AvatarStatus::Online);
/// let team = AvatarGroup::new().max(3);
/// team.add(&ada);
/// team.add(&alan);
/// ```
///
/// Cloning gives another handle to the same avatar, not a copy.
#[derive(Clone)]
pub struct Avatar(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    name: RefCell<String>,
    bitmap: RefCell<Option<Rc<Bitmap>>>,
    size: Cell<f32>,
    shape: Cell<AvatarShape>,
    status: Cell<AvatarStatus>,
    /// `Some`: overrides the color picked from the name.
    color: Cell<Option<Color>>,
    ring: Cell<(f32, Option<Color>)>,
    on_click: RefCell<Option<ClickFn>>,
}

impl Avatar {
    /// An avatar for `name`, showing its initials until given a picture.
    pub fn new(name: impl Into<String>) -> Self {
        Avatar(Rc::new(Inner {
            base: WidgetBase::default(),
            name: RefCell::new(name.into()),
            bitmap: RefCell::new(None),
            size: Cell::new(SIZE),
            shape: Cell::new(AvatarShape::Circle),
            status: Cell::new(AvatarStatus::None),
            color: Cell::new(None),
            ring: Cell::new((0.0, None)),
            on_click: RefCell::new(None),
        }))
    }

    /// Show the picture of `image` (cropped to fill the avatar).
    pub fn image(self, image: &Image) -> Self {
        *self.0.bitmap.borrow_mut() = Some(image.bitmap());
        self
    }

    /// Show these pixels as the picture.
    pub fn bitmap(self, bitmap: Bitmap) -> Self {
        self.set_bitmap(Some(bitmap));
        self
    }

    /// Diameter (or side) in logical pixels; default 40.
    pub fn size(self, size: f32) -> Self {
        self.set_size(size);
        self
    }

    pub fn shape(self, shape: AvatarShape) -> Self {
        self.0.shape.set(shape);
        self
    }

    pub fn status(self, status: AvatarStatus) -> Self {
        self.set_status(status);
        self
    }

    /// Background color behind the initials, instead of one from the name.
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// A `width`-pixel ring around the avatar; `None` color uses the
    /// window background, which makes overlapping avatars stand apart.
    pub fn ring(self, width: f32, color: Option<Color>) -> Self {
        self.0.ring.set((width.max(0.0), color));
        self
    }

    pub fn name(&self) -> String {
        self.0.name.borrow().clone()
    }

    pub fn set_name(&self, name: impl Into<String>) {
        *self.0.name.borrow_mut() = name.into();
    }

    /// The letters shown without a picture.
    pub fn initials(&self) -> String {
        initials(&self.0.name.borrow())
    }

    /// Change the picture; `None` goes back to the initials.
    pub fn set_bitmap(&self, bitmap: Option<Bitmap>) {
        *self.0.bitmap.borrow_mut() = bitmap.map(Rc::new);
    }

    pub fn set_size(&self, size: f32) {
        self.0.size.set(size.max(8.0));
    }

    pub fn get_size(&self) -> f32 {
        self.0.size.get()
    }

    pub fn set_status(&self, status: AvatarStatus) {
        self.0.status.set(status);
    }

    pub fn get_status(&self) -> AvatarStatus {
        self.0.status.get()
    }

    /// Run `f` when the avatar is clicked.
    pub fn on_click(&self, f: impl FnMut(&Avatar) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    fn radius(&self, r: Rect) -> f32 {
        match self.0.shape.get() {
            AvatarShape::Circle => r.w.max(r.h),
            AvatarShape::Rounded => r.w.min(r.h) / 4.0,
            AvatarShape::Square => 0.0,
        }
    }

    /// Draw the avatar into `r` (used by `AvatarGroup` too).
    pub(crate) fn paint_in(&self, canvas: &mut Canvas, r: Rect) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let t = theme::current();
        let mut radius = self.radius(r);
        let mut inner = r;
        let (ring, ring_color) = self.0.ring.get();
        if ring > 0.0 {
            canvas.fill_rounded_rect(r, radius, ring_color.unwrap_or(t.background));
            inner = r.inset(ring);
            radius = (radius - ring).max(0.0);
        }
        let name = self.0.name.borrow();
        match &*self.0.bitmap.borrow() {
            Some(bitmap) => {
                let size = Size::new(bitmap.width() as f32, bitmap.height() as f32);
                let dest = fit_rect(ImageFit::Cover, size, inner, (Align::Center, Align::Center));
                let style = ImageStyle { clip: Some(inner), radius, ..Default::default() };
                canvas.draw_image(bitmap, dest, style);
            }
            None => {
                let bg = self.0.color.get().unwrap_or_else(|| name_color(&name));
                canvas.fill_rounded_rect(inner, radius, bg);
                let label = initials(&name);
                let font = (inner.h * INITIALS_SCALE).max(6.0);
                let m = canvas.text().measure(&label, font);
                let pos = Point::new(inner.x + (inner.w - m.w) / 2.0, inner.y + (inner.h - m.h) / 2.0);
                display_kit::draw_text(canvas, &label, pos, font, display_kit::contrast(bg), true);
            }
        }
        if let Some(color) = self.0.status.get().color() {
            let d = (r.w * STATUS_SCALE).max(6.0);
            // On the circle's edge for round avatars, in the corner otherwise.
            let k = if self.0.shape.get() == AvatarShape::Circle { 0.854 } else { 1.0 };
            let c = Point::new(r.x + r.w / 2.0 * (1.0 + k * 0.82), r.y + r.h / 2.0 * (1.0 + k * 0.82));
            let outer = Rect::new(Point::new(c.x - d / 2.0 - 2.0, c.y - d / 2.0 - 2.0), Size::new(d + 4.0, d + 4.0));
            canvas.fill_rounded_rect(outer, outer.w, t.background);
            canvas.fill_rounded_rect(outer.inset(2.0), d, color);
        }
    }
}

impl Widget for Avatar {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        Some(access(self))
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let s = self.0.size.get();
        let size = constraints.constrain(Size::new(s, s));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        self.paint_in(canvas, self.rect());
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let r = self.rect();
        if self.0.on_click.borrow().is_none() || !(r.contains(press) && r.contains(release)) {
            return;
        }
        let avatar = self.clone();
        out.push(Box::new(move || {
            let Some(mut f) = avatar.0.on_click.borrow_mut().take() else { return };
            f(&avatar);
            let mut slot = avatar.0.on_click.borrow_mut();
            if slot.is_none() {
                *slot = Some(f);
            }
        }));
    }
}

/// Avatars in a row, overlapping, with a "+N" bubble for those past `max`.
/// Every avatar is drawn at the group's size with a ring in the window
/// background so the overlaps stay readable.
///
/// ```ignore
/// let team = AvatarGroup::new().size(32.0).max(4);
/// for name in ["Ada Lovelace", "Alan Turing", "Grace Hopper", "Linus T", "Ken Thompson"] {
///     team.add(&Avatar::new(name));
/// }
/// // Shows four avatars and "+1".
/// ```
///
/// Cloning gives another handle to the same group, not a copy.
#[derive(Clone)]
pub struct AvatarGroup(Rc<GroupInner>);

struct GroupInner {
    base: WidgetBase,
    avatars: RefCell<Vec<Avatar>>,
    size: Cell<f32>,
    /// How much each avatar covers the one before it.
    overlap: Cell<f32>,
    /// Most avatars shown before "+N"; `None` shows them all.
    max: Cell<Option<usize>>,
}

impl Default for AvatarGroup {
    fn default() -> Self {
        Self::new()
    }
}

impl AvatarGroup {
    pub fn new() -> Self {
        AvatarGroup(Rc::new(GroupInner {
            base: WidgetBase::default(),
            avatars: RefCell::new(Vec::new()),
            size: Cell::new(32.0),
            overlap: Cell::new(10.0),
            max: Cell::new(None),
        }))
    }

    /// Size of every avatar (default 32).
    pub fn size(self, size: f32) -> Self {
        self.0.size.set(size.max(8.0));
        self
    }

    /// How far each avatar slides over the previous one (default 10).
    pub fn overlap(self, overlap: f32) -> Self {
        self.0.overlap.set(overlap.max(0.0));
        self
    }

    /// Show at most `max` avatars, then a "+N" bubble for the rest.
    pub fn max(self, max: usize) -> Self {
        self.0.max.set(Some(max.max(1)));
        self
    }

    pub fn add(&self, avatar: &Avatar) {
        self.0.avatars.borrow_mut().push(avatar.clone());
    }

    pub fn clear(&self) {
        self.0.avatars.borrow_mut().clear();
    }

    pub fn len(&self) -> usize {
        self.0.avatars.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many avatars are shown, and how many the "+N" bubble counts.
    fn split(&self) -> (usize, usize) {
        let n = self.len();
        match self.0.max.get() {
            Some(max) if n > max => (max, n - max),
            _ => (n, 0),
        }
    }
}

impl Widget for AvatarGroup {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let (r, s) = (self.rect(), self.0.size.get());
        let step = (s - self.0.overlap.get()).max(1.0);
        let place = |i: usize| Rect::new(Point::new(r.x + step * i as f32, r.y), Size::new(s, s));
        let (shown, more) = self.split();
        let mut node = AccessNode::new(AccessRole::Group);
        for (i, avatar) in self.0.avatars.borrow().iter().take(shown).enumerate() {
            let mut part = access(avatar);
            // In a group they take no clicks.
            (part.role, part.clickable) = (AccessRole::Image, false);
            node.push_part(i as u64, part.rect(place(i)));
        }
        if more > 0 {
            let part = AccessNode::new(AccessRole::Label).name(format!("{more} more")).rect(place(shown));
            node.push_part(1 << 32, part);
        }
        Some(node)
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let (shown, more) = self.split();
        let slots = shown + usize::from(more > 0);
        let s = self.0.size.get();
        let step = (s - self.0.overlap.get()).max(1.0);
        let w = if slots == 0 { 0.0 } else { s + step * (slots - 1) as f32 };
        let size = constraints.constrain(Size::new(w, s));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let r = self.rect();
        let t = theme::current();
        let (shown, more) = self.split();
        let s = self.0.size.get();
        let step = (s - self.0.overlap.get()).max(1.0);
        let ring = (s / 16.0).clamp(1.5, 3.0);
        canvas.with_clip(r.inset(-4.0), |canvas| {
            for (i, avatar) in self.0.avatars.borrow().iter().take(shown).enumerate() {
                let at = Rect::new(Point::new(r.x + step * i as f32, r.y), Size::new(s, s));
                let radius = avatar.radius(at);
                canvas.fill_rounded_rect(at.inset(-ring), radius + ring, t.background);
                avatar.paint_in(canvas, at);
            }
            if more > 0 {
                let at = Rect::new(Point::new(r.x + step * shown as f32, r.y), Size::new(s, s));
                canvas.fill_rounded_rect(at.inset(-ring), s, t.background);
                canvas.fill_rounded_rect(at, s, t.button);
                let label = format!("+{more}");
                let font = (s * 0.36).max(6.0);
                let m = canvas.text().measure(&label, font);
                let pos = Point::new(at.x + (s - m.w) / 2.0, at.y + (s - m.h) / 2.0);
                canvas.draw_text(&label, pos, font, t.on_button);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_and_colors() {
        assert_eq!(initials("Ada Lovelace"), "AL");
        assert_eq!(initials("  grace  brewster murray hopper "), "GH");
        assert_eq!(initials("plato"), "P");
        assert_eq!(initials(""), "?");
        assert_eq!(name_color("Ada"), name_color("Ada"));
        assert_eq!(Avatar::new("Alan Turing").initials(), "AT");
    }

    #[test]
    fn group_shows_max_and_a_bubble() {
        let Ok(text) = Text::load_default() else { return };
        let group = AvatarGroup::new().size(30.0).overlap(10.0).max(3);
        for name in ["a", "b", "c", "d", "e"] {
            group.add(&Avatar::new(name));
        }
        assert_eq!(group.split(), (3, 2));
        let size = group.layout(&text, Point::ZERO, Constraints::loose(Size::new(500.0, 500.0)));
        // Four slots (three avatars and "+2"), each 20 apart.
        assert_eq!(size, Size::new(30.0 + 3.0 * 20.0, 30.0));
        let one = Avatar::new("x").size(56.0);
        assert_eq!(one.layout(&text, Point::ZERO, Constraints::loose(Size::new(500.0, 500.0))), Size::new(56.0, 56.0));
    }
}
