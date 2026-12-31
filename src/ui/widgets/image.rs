use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::bitmap::Bitmap;
use crate::render::canvas::{Canvas, ImageStyle};
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Align, Constraints, Input, Sizing, Widget, WidgetBase};

/// Size of a placeholder with nothing else to go by.
const PLACEHOLDER: f32 = 64.0;

type ClickFn = Box<dyn FnMut(&Image)>;

/// How an `Image` sizes its picture inside the widget's rect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageFit {
    /// Natural size (one image pixel per logical pixel), cropped if too big.
    None,
    /// As large as fits entirely, keeping the aspect ratio (may leave bars).
    #[default]
    Contain,
    /// Covers the whole rect, keeping the aspect ratio (edges cropped).
    Cover,
    /// Stretched to exactly the rect, aspect ratio ignored.
    Fill,
    /// Like `Contain`, but never larger than natural size.
    ScaleDown,
}

/// Shows a bitmap.
///
/// One image pixel is one logical pixel, so images grow with the UI scale
/// (HiDPI). By default the widget is as big as the image (`Sizing::Fit`);
/// give it a `width`/`height` and pick an `ImageFit` for how the picture
/// fills that. With only one of them fixed, the other follows the image's
/// aspect ratio. Scaled images are filtered bilinearly unless
/// `.smooth(false)`; transparent pixels are blended over what is behind.
///
/// Files: `Image::load` reads BMP and binary PPM/PGM/PAM, and PNG when
/// the crate's `png` feature is on.
///
/// ```ignore
/// let photo = Image::load("photo.png")?
///     .width(Sizing::Fixed(200.0))
///     .height(Sizing::Fixed(120.0))
///     .fit(ImageFit::Cover)
///     .radius(8.0);
/// panel.add(&photo);
///
/// // Or from pixels you made yourself:
/// let gradient = Image::from_fn(64, 64, |x, y| Color::rgb(((x * 4) << 16 | (y * 4) << 8) as u32));
/// ```
///
/// An image with no pixels (`Image::placeholder`, or a file that could not
/// be read with `Image::load_or_placeholder`) shows a gray box with a
/// picture icon instead. `grayscale(true)` drops the colors, e.g. for a
/// disabled or "offline" look, and `on_click` makes it clickable.
///
/// ```ignore
/// let thumb = Image::load_or_placeholder("missing.png")
///     .width(Sizing::Fixed(120.0))
///     .height(Sizing::Fixed(80.0));
/// let faded = Image::load("logo.png")?.grayscale(true).opacity(0.5);
/// ```
///
/// Cloning gives another handle to the same image, not a copy.
#[derive(Clone)]
pub struct Image(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    bitmap: RefCell<Rc<Bitmap>>,
    fit: Cell<ImageFit>,
    align: Cell<(Align, Align)>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    radius: Cell<f32>,
    opacity: Cell<f32>,
    smooth: Cell<bool>,
    border: Cell<(f32, Color)>,
    grayscale: Cell<bool>,
    /// The bitmap without colors, made when first needed.
    gray: RefCell<Option<Rc<Bitmap>>>,
    on_click: RefCell<Option<ClickFn>>,
}

impl Image {
    /// From raw RGBA8 pixels (straight alpha, rows top to bottom).
    /// Panics unless `pixels.len() == width * height * 4`.
    pub fn from_rgba(width: usize, height: usize, pixels: Vec<u8>) -> Self {
        Self::from_bitmap(Bitmap::from_rgba(width, height, pixels))
    }

    /// Generate the pixels: `f(x, y)` gives each one's color.
    pub fn from_fn(width: usize, height: usize, f: impl FnMut(usize, usize) -> Color) -> Self {
        Self::from_bitmap(Bitmap::from_fn(width, height, f))
    }

    pub fn from_bitmap(bitmap: Bitmap) -> Self {
        Image(Rc::new(Inner {
            base: WidgetBase::default(),
            bitmap: RefCell::new(Rc::new(bitmap)),
            fit: Cell::new(ImageFit::default()),
            align: Cell::new((Align::Center, Align::Center)),
            width: Cell::new(Sizing::Fit),
            height: Cell::new(Sizing::Fit),
            radius: Cell::new(0.0),
            opacity: Cell::new(1.0),
            smooth: Cell::new(true),
            border: Cell::new((0.0, Color::rgb(0))),
            grayscale: Cell::new(false),
            gray: RefCell::new(None),
            on_click: RefCell::new(None),
        }))
    }

    /// An image with no pixels yet: draws a gray box with a picture icon,
    /// 64x64 unless given a `width`/`height`. Fill it in with `set_bitmap`.
    pub fn placeholder() -> Self {
        Self::from_rgba(0, 0, Vec::new())
    }

    /// Read an image file, or show a placeholder if it can't be read.
    pub fn load_or_placeholder(path: impl AsRef<std::path::Path>) -> Self {
        Self::load(path).unwrap_or_else(|_| Self::placeholder())
    }

    /// Decode an image file's bytes (PNG with the `png` feature, BMP, PPM, PGM, PAM).
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        Bitmap::decode(bytes).map(Self::from_bitmap)
    }

    /// Read an image file (PNG with the `png` feature, BMP, PPM, PGM, PAM).
    pub fn load(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        Bitmap::load(path).map(Self::from_bitmap)
    }

    /// How the picture fills the widget (default `ImageFit::Contain`).
    pub fn fit(self, fit: ImageFit) -> Self {
        self.0.fit.set(fit);
        self
    }

    /// Where the picture sits when it does not exactly fill the widget, or
    /// which part shows when cropped (default centered both ways).
    pub fn align(self, horizontal: Align, vertical: Align) -> Self {
        self.0.align.set((horizontal, vertical));
        self
    }

    /// Widget width (default `Sizing::Fit`: the image's own width).
    pub fn width(self, width: Sizing) -> Self {
        self.0.width.set(width);
        self
    }

    /// Widget height (default `Sizing::Fit`: the image's own height).
    pub fn height(self, height: Sizing) -> Self {
        self.0.height.set(height);
        self
    }

    /// Round the corners of what is drawn by `radius` logical pixels.
    pub fn radius(self, radius: f32) -> Self {
        self.0.radius.set(radius);
        self
    }

    /// Round fully: a circle when the widget is square, a pill otherwise.
    /// Handy for avatars (with `.fit(ImageFit::Cover)`).
    pub fn circle(self) -> Self {
        self.radius(f32::MAX)
    }

    /// A `width`-pixel ring of `color` drawn inside the edge of the visible
    /// picture, following its rounded corners (default none).
    pub fn border(self, width: f32, color: Color) -> Self {
        self.0.border.set((width.max(0.0), color));
        self
    }

    /// Overall transparency, 0 (invisible) to 1 (default).
    pub fn opacity(self, opacity: f32) -> Self {
        self.set_opacity(opacity);
        self
    }

    /// Bilinear filtering when scaled (default true); false keeps hard
    /// pixel edges, for pixel art.
    pub fn smooth(self, smooth: bool) -> Self {
        self.0.smooth.set(smooth);
        self
    }

    /// Show the picture in shades of gray.
    pub fn grayscale(self, on: bool) -> Self {
        self.set_grayscale(on);
        self
    }

    pub fn set_grayscale(&self, on: bool) {
        self.0.grayscale.set(on);
    }

    /// Run `f` when the image is clicked.
    pub fn on_click(&self, f: impl FnMut(&Image) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    /// Whether there are no pixels (it shows the placeholder).
    pub fn is_placeholder(&self) -> bool {
        let b = self.0.bitmap.borrow();
        b.width() == 0 || b.height() == 0
    }

    /// The pixels to draw: the bitmap, or its gray copy.
    fn shown_bitmap(&self) -> Rc<Bitmap> {
        if !self.0.grayscale.get() {
            return self.bitmap();
        }
        let mut gray = self.0.gray.borrow_mut();
        gray.get_or_insert_with(|| {
            let b = self.0.bitmap.borrow();
            Rc::new(Bitmap::from_fn(b.width(), b.height(), |x, y| {
                let c = b.pixel(x, y);
                let l = (0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32).round() as u8;
                Color { r: l, g: l, b: l, a: c.a }
            }))
        })
        .clone()
    }

    pub fn set_opacity(&self, opacity: f32) {
        self.0.opacity.set(opacity.clamp(0.0, 1.0));
    }

    /// Show different pixels (takes effect on the next layout/paint).
    pub fn set_bitmap(&self, bitmap: Bitmap) {
        *self.0.bitmap.borrow_mut() = Rc::new(bitmap);
        self.0.gray.borrow_mut().take();
    }

    /// Show different raw RGBA8 pixels (see `from_rgba`).
    pub fn set_rgba(&self, width: usize, height: usize, pixels: Vec<u8>) {
        self.set_bitmap(Bitmap::from_rgba(width, height, pixels));
    }

    /// The pixels shown.
    pub fn bitmap(&self) -> Rc<Bitmap> {
        self.0.bitmap.borrow().clone()
    }

    /// The image's own size in pixels.
    pub fn image_size(&self) -> Size {
        let b = self.0.bitmap.borrow();
        Size::new(b.width() as f32, b.height() as f32)
    }
}

/// Where a picture of natural size `image` goes inside `room` for `fit`;
/// the result may stick out of `room` (`None`, `Cover`).
pub(crate) fn fit_rect(fit: ImageFit, image: Size, room: Rect, align: (Align, Align)) -> Rect {
    let (iw, ih) = (image.w.max(f32::MIN_POSITIVE), image.h.max(f32::MIN_POSITIVE));
    let contain = (room.w / iw).min(room.h / ih);
    let size = match fit {
        ImageFit::None => image,
        ImageFit::Fill => Size::new(room.w, room.h),
        ImageFit::Contain => Size::new(iw * contain, ih * contain),
        ImageFit::Cover => {
            let k = (room.w / iw).max(room.h / ih);
            Size::new(iw * k, ih * k)
        }
        ImageFit::ScaleDown => {
            let k = contain.min(1.0);
            Size::new(iw * k, ih * k)
        }
    };
    // Unlike `Align::offset`, the free space may be negative (cropping).
    let offset = |a: Align, free: f32| match a {
        Align::Start => 0.0,
        Align::Center => free / 2.0,
        Align::End => free,
    };
    Rect::new(Point::new(room.x + offset(align.0, room.w - size.w), room.y + offset(align.1, room.h - size.h)), size)
}

impl Widget for Image {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// Left out unless it can be clicked or has an `accessible_name`.
    fn access_node(&self) -> Option<AccessNode> {
        Some(match self.0.on_click.borrow().is_some() {
            true => AccessNode::new(AccessRole::Button).clickable(),
            false => AccessNode::new(AccessRole::Image),
        })
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let mut natural = self.image_size();
        if self.is_placeholder() {
            natural = Size::new(PLACEHOLDER, PLACEHOLDER);
        }
        let pick = |sizing: Sizing, max: f32| match sizing {
            Sizing::Fit => None,
            Sizing::Fixed(v) => Some(v),
            Sizing::Fill if max.is_finite() => Some(max),
            Sizing::Fill => None,
        };
        let w = pick(self.0.width.get(), constraints.max.w);
        let h = pick(self.0.height.get(), constraints.max.h);
        // With one side given, the other keeps the image's aspect ratio.
        let (aw, ah) = (natural.w.max(1.0), natural.h.max(1.0));
        let size = match (w, h) {
            (Some(w), Some(h)) => Size::new(w, h),
            (Some(w), None) => Size::new(w, w * ah / aw),
            (None, Some(h)) => Size::new(h * aw / ah, h),
            (None, None) => natural,
        };
        let size = constraints.constrain(size);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let rect = self.rect();
        if self.is_placeholder() {
            self.paint_placeholder(canvas, rect);
            return;
        }
        let bitmap = self.shown_bitmap();
        let mut dest = fit_rect(self.0.fit.get(), self.image_size(), rect, self.0.align.get());
        // Unscaled pictures land on whole pixels, so they stay sharp.
        if dest.w == self.image_size().w && dest.h == self.image_size().h {
            dest = Rect::new(Point::new(dest.x.round(), dest.y.round()), Size::new(dest.w, dest.h));
        }
        // Round only the part that is visible.
        let x0 = dest.x.max(rect.x);
        let y0 = dest.y.max(rect.y);
        let x1 = (dest.x + dest.w).min(rect.x + rect.w);
        let y1 = (dest.y + dest.h).min(rect.y + rect.h);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let visible = Rect::new(Point::new(x0, y0), Size::new(x1 - x0, y1 - y0));
        let opacity = self.0.opacity.get();
        let mut radius = self.0.radius.get();
        let mut clip = visible;
        let (border, color) = self.0.border.get();
        if border > 0.0 && opacity > 0.0 {
            let ring = Color { a: (color.a as f32 * opacity).round() as u8, ..color };
            canvas.fill_rounded_rect(visible, radius, ring);
            // The picture sits inside the ring, its corners concentric with it.
            let b = border.min(visible.w / 2.0).min(visible.h / 2.0);
            radius = (radius.min(visible.w / 2.0).min(visible.h / 2.0) - b).max(0.0);
            clip = Rect::new(
                Point::new(visible.x + b, visible.y + b),
                Size::new(visible.w - 2.0 * b, visible.h - 2.0 * b),
            );
        }
        canvas.draw_image(&bitmap, dest, ImageStyle { opacity, smooth: self.0.smooth.get(), clip: Some(clip), radius });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let r = self.rect();
        if self.0.on_click.borrow().is_none() || !(r.contains(press) && r.contains(release)) {
            return;
        }
        let image = self.clone();
        out.push(Box::new(move || {
            let Some(mut f) = image.0.on_click.borrow_mut().take() else { return };
            f(&image);
            let mut slot = image.0.on_click.borrow_mut();
            if slot.is_none() {
                *slot = Some(f);
            }
        }));
    }
}

impl Image {
    /// A gray box with a picture icon, in the image's shape and border.
    fn paint_placeholder(&self, canvas: &mut Canvas, rect: Rect) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let t = theme::current();
        let radius = self.0.radius.get();
        let (border, color) = self.0.border.get();
        canvas.with_opacity(self.0.opacity.get(), |canvas| {
            canvas.fill_rounded_rect(rect, radius, t.surface);
            if border > 0.0 {
                crate::ui::widgets::display_kit::ring(canvas, rect, radius, border, color);
            }
            let s = (rect.w.min(rect.h) * 0.4).min(48.0);
            let icon = Rect::new(Point::new(rect.x + (rect.w - s) / 2.0, rect.y + (rect.h - s) / 2.0), Size::new(s, s));
            icons::draw(canvas, Icon::Image, icon, t.text_dim);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CENTER: (Align, Align) = (Align::Center, Align::Center);

    fn room() -> Rect {
        Rect::new(Point::new(10.0, 20.0), Size::new(100.0, 50.0))
    }

    #[test]
    fn fit_modes() {
        let img = Size::new(200.0, 200.0);
        let r = |x, y, w, h| Rect::new(Point::new(x, y), Size::new(w, h));
        assert_eq!(fit_rect(ImageFit::Contain, img, room(), CENTER), r(35.0, 20.0, 50.0, 50.0));
        assert_eq!(fit_rect(ImageFit::Cover, img, room(), CENTER), r(10.0, -5.0, 100.0, 100.0));
        assert_eq!(fit_rect(ImageFit::Fill, img, room(), CENTER), room());
        assert_eq!(fit_rect(ImageFit::None, img, room(), CENTER), r(-40.0, -55.0, 200.0, 200.0));
        assert_eq!(fit_rect(ImageFit::None, img, room(), (Align::Start, Align::End)), r(10.0, -130.0, 200.0, 200.0));
        // ScaleDown shrinks big images, leaves small ones alone.
        assert_eq!(fit_rect(ImageFit::ScaleDown, img, room(), CENTER), r(35.0, 20.0, 50.0, 50.0));
        let small = Size::new(20.0, 10.0);
        assert_eq!(fit_rect(ImageFit::ScaleDown, small, room(), (Align::End, Align::Start)), r(90.0, 20.0, 20.0, 10.0));
    }

    #[test]
    fn layout_keeps_aspect_ratio() {
        let Ok(text) = Text::load_default() else { return };
        let c = Constraints::loose(Size::new(1000.0, 1000.0));
        let img = Image::from_rgba(40, 20, vec![0; 40 * 20 * 4]);
        assert_eq!(img.layout(&text, Point::ZERO, c), Size::new(40.0, 20.0));
        let img = img.width(Sizing::Fixed(100.0));
        assert_eq!(img.layout(&text, Point::ZERO, c), Size::new(100.0, 50.0));
        let img = img.height(Sizing::Fill);
        assert_eq!(img.layout(&text, Point::ZERO, c), Size::new(100.0, 1000.0));
    }

    /// Run `draw` on a `w` x `h` white canvas at `scale`; return its pixels.
    fn render(w: usize, h: usize, scale: f32, draw: impl FnOnce(&mut Canvas)) -> Option<Vec<u32>> {
        let text = Text::load_default().ok()?;
        let mut buf = vec![0xFFFFFF; w * h];
        let mut canvas = Canvas::new(&mut buf, w, h, scale, &text);
        draw(&mut canvas);
        Some(buf)
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(Point::new(x, y), Size::new(w, h))
    }

    fn red(p: u32) -> u32 {
        (p >> 16) & 0xFF
    }

    #[test]
    fn blit_one_to_one_is_exact() {
        let bmp = Bitmap::from_fn(3, 2, |x, y| Color::rgb((x as u32 * 50) << 16 | (y as u32 * 60)));
        let Some(buf) = render(5, 4, 1.0, |c| c.draw_image(&bmp, rect(1.0, 1.0, 3.0, 2.0), ImageStyle::default()))
        else {
            return;
        };
        for y in 0..4 {
            for x in 0..5 {
                let want = if (1..4).contains(&x) && (1..3).contains(&y) {
                    (((x as u32 - 1) * 50) << 16) | ((y as u32 - 1) * 60)
                } else {
                    0xFFFFFF
                };
                assert_eq!(buf[y * 5 + x], want, "pixel {x},{y}");
            }
        }
    }

    #[test]
    fn blit_blends_alpha_and_opacity() {
        let bmp = Bitmap::from_rgba(1, 1, vec![255, 0, 0, 128]);
        let Some(buf) = render(1, 1, 1.0, |c| c.draw_image(&bmp, rect(0.0, 0.0, 1.0, 1.0), ImageStyle::default()))
        else {
            return;
        };
        assert_eq!(buf[0], 0xFF7F7F);
        let Some(buf) = render(1, 1, 1.0, |c| {
            let style = ImageStyle { opacity: 0.0, ..Default::default() };
            c.draw_image(&bmp, rect(0.0, 0.0, 1.0, 1.0), style)
        }) else {
            return;
        };
        assert_eq!(buf[0], 0xFFFFFF);
    }

    #[test]
    fn upscale_bilinear_and_nearest() {
        let bmp = Bitmap::from_rgba(2, 1, vec![0, 0, 0, 255, 255, 255, 255, 255]);
        let dest = rect(0.0, 0.0, 2.0, 0.5);
        // Scale 2: 2x1 logical = 4x1 physical, each image pixel spans two.
        let Some(smooth) = render(4, 1, 2.0, |c| c.draw_image(&bmp, dest, ImageStyle::default())) else {
            return;
        };
        assert_eq!(smooth.iter().map(|&p| red(p)).collect::<Vec<_>>(), [0, 64, 191, 255]);
        let style = ImageStyle { smooth: false, ..Default::default() };
        let Some(sharp) = render(4, 1, 2.0, |c| c.draw_image(&bmp, dest, style)) else {
            return;
        };
        assert_eq!(sharp.iter().map(|&p| red(p)).collect::<Vec<_>>(), [0, 0, 255, 255]);
    }

    #[test]
    fn downscale_averages() {
        // A 4x1 checker shrunk to 1 pixel averages to mid gray.
        let bmp = Bitmap::from_fn(4, 1, |x, _| Color::rgb(if x % 2 == 0 { 0 } else { 0xFFFFFF }));
        let Some(buf) = render(1, 1, 1.0, |c| c.draw_image(&bmp, rect(0.0, 0.0, 1.0, 1.0), ImageStyle::default()))
        else {
            return;
        };
        assert!((120..=135).contains(&red(buf[0])), "{:x}", buf[0]);
    }

    #[test]
    fn rounded_corners_and_cover_crop() {
        // A red/blue image twice as wide as the widget: Cover crops the sides.
        let img = Image::from_fn(40, 10, |x, _| Color::rgb(if x < 20 { 0xFF0000 } else { 0x0000FF }))
            .width(Sizing::Fixed(10.0))
            .height(Sizing::Fixed(10.0))
            .fit(ImageFit::Cover)
            .align(Align::Start, Align::Center)
            .radius(5.0);
        let Some(buf) = render(12, 12, 1.0, |c| {
            img.layout(c.text(), Point::new(1.0, 1.0), Constraints::loose(Size::new(12.0, 12.0)));
            img.paint(c, &Input::default());
        }) else {
            return;
        };
        // Center is red (left half shown), corners stay white, outside untouched.
        assert_eq!(buf[6 * 12 + 6], 0xFF0000);
        assert_eq!(buf[12 + 1], 0xFFFFFF);
        assert_eq!(buf[6 * 12 + 11], 0xFFFFFF);
    }

    #[test]
    fn placeholder_and_grayscale() {
        let Ok(text) = Text::load_default() else { return };
        let c = Constraints::loose(Size::new(1000.0, 1000.0));
        let empty = Image::placeholder();
        assert!(empty.is_placeholder());
        assert_eq!(empty.layout(&text, Point::ZERO, c), Size::new(PLACEHOLDER, PLACEHOLDER));
        assert!(Image::load_or_placeholder("/no/such/file.png").is_placeholder());
        let img = Image::from_fn(1, 1, |_, _| Color::rgb(0xFF0000)).grayscale(true);
        let gray = img.shown_bitmap().pixel(0, 0);
        assert_eq!((gray.r, gray.g, gray.b), (76, 76, 76));
        img.set_grayscale(false);
        assert_eq!(img.shown_bitmap().pixel(0, 0).r, 255);
    }

    #[test]
    fn border_ring_inside_edge() {
        let img = Image::from_fn(10, 10, |_, _| Color::rgb(0xFF0000))
            .width(Sizing::Fixed(10.0))
            .border(2.0, Color::rgb(0x0000FF));
        let Some(buf) = render(10, 10, 1.0, |c| {
            img.layout(c.text(), Point::ZERO, Constraints::loose(Size::new(10.0, 10.0)));
            img.paint(c, &Input::default());
        }) else {
            return;
        };
        assert_eq!(buf[5 * 10], 0x0000FF);
        assert_eq!(buf[5 * 10 + 1], 0x0000FF);
        assert_eq!(buf[5 * 10 + 2], 0xFF0000);
        assert_eq!(buf[5 * 10 + 5], 0xFF0000);
    }
}
