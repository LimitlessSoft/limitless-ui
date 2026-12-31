//! How a box's edge looks: its border and its shadow. `Panel`, `Card` and
//! `Stack` take both.

use crate::base::color::Color;
use crate::base::geometry::Rect;
use crate::render::canvas::Canvas;
use crate::render::stroke::{Dash, Shadow};
use crate::ui::theme;

/// The line around a box, drawn inside its edge. It takes no room of its
/// own: give the box some padding if the border is thick.
///
/// ```
/// use limitless_ui::prelude::*;
/// let dashed = Panel::new().border(Border::all(2.0).dashed().color(Color::rgb(0x4F7DF3)));
/// // Only a line below.
/// let underlined = Stack::vertical().border(Border::NONE.bottom(1.0));
/// // Thick on the left, thin around the rest.
/// let quote = Panel::new().border(Border::all(1.0).left(4.0));
/// // `true` is a thin line in the theme's border color.
/// let plain = Panel::new().border(true);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    /// Width of each side; 0 draws none there.
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// `None`: the widget's `border_color`, else the theme's border color.
    pub color: Option<Color>,
    pub style: BorderStyle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum BorderStyle {
    #[default]
    Solid,
    /// `None`: dashes that fit the border's width.
    Dashed(Option<Dash>),
}

impl Border {
    pub const NONE: Border = Border::all(0.0);

    /// The same width on every side.
    pub const fn all(width: f32) -> Self {
        Border { left: width, top: width, right: width, bottom: width, color: None, style: BorderStyle::Solid }
    }

    pub const fn left(self, width: f32) -> Self {
        Border { left: width, ..self }
    }

    pub const fn top(self, width: f32) -> Self {
        Border { top: width, ..self }
    }

    pub const fn right(self, width: f32) -> Self {
        Border { right: width, ..self }
    }

    pub const fn bottom(self, width: f32) -> Self {
        Border { bottom: width, ..self }
    }

    pub const fn color(self, color: Color) -> Self {
        Border { color: Some(color), ..self }
    }

    /// Dashes three times as long as the border is wide, and gaps twice.
    pub const fn dashed(self) -> Self {
        Border { style: BorderStyle::Dashed(None), ..self }
    }

    /// Dashes of your own length.
    pub const fn dash(self, dash: Dash) -> Self {
        Border { style: BorderStyle::Dashed(Some(dash)), ..self }
    }

    /// Whether there is nothing to draw.
    pub fn is_none(&self) -> bool {
        self.widths().iter().all(|&w| w <= 0.0)
    }

    fn widths(&self) -> [f32; 4] {
        [self.left, self.top, self.right, self.bottom]
    }

    /// Draw it inside the edge of `r`, in `color` unless it has its own.
    pub fn paint(&self, canvas: &mut Canvas, r: Rect, radius: f32, color: Color) {
        if self.is_none() {
            return;
        }
        let color = self.color.unwrap_or(color);
        let widths = self.widths();
        let same = widths.iter().all(|&w| w == widths[0]);
        match self.style {
            BorderStyle::Solid if same => canvas.stroke_rounded_rect(r, radius, widths[0], color),
            BorderStyle::Solid => canvas.stroke_rounded_rect_sides(r, radius, widths, color),
            BorderStyle::Dashed(dash) => {
                let fitting = |w: f32| dash.unwrap_or(Dash::new(3.0 * w.max(1.0), 2.0 * w.max(1.0)));
                if same {
                    return canvas.stroke_dashed_rounded_rect(r, radius, widths[0], fitting(widths[0]), color);
                }
                for (i, &w) in widths.iter().enumerate() {
                    let side = std::array::from_fn(|n| n == i);
                    canvas.stroke_dashed_sides(r, radius, w, fitting(w), side, color.into());
                }
            }
        }
    }
}

impl Default for Border {
    fn default() -> Self {
        Border::NONE
    }
}

/// `true` is a 1px line, `false` none.
impl From<bool> for Border {
    fn from(on: bool) -> Self {
        Border::all(if on { 1.0 } else { 0.0 })
    }
}

/// Which shadow a box has. `true` and `false` work too, and so does a
/// `Shadow` of your own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum BoxShadow {
    #[default]
    None,
    /// `Theme::shadow`: a box resting on the page.
    Raised,
    /// `Theme::popup_shadow`: a box floating above it, like a menu.
    Floating,
    Custom(Shadow),
}

impl BoxShadow {
    /// The shadow in the current theme.
    pub fn resolve(self) -> Shadow {
        match self {
            BoxShadow::None => Shadow::NONE,
            BoxShadow::Raised => theme::current().shadow,
            BoxShadow::Floating => theme::current().popup_shadow,
            BoxShadow::Custom(shadow) => shadow,
        }
    }
}

/// `true` is `Raised`, `false` none.
impl From<bool> for BoxShadow {
    fn from(on: bool) -> Self {
        if on {
            BoxShadow::Raised
        } else {
            BoxShadow::None
        }
    }
}

impl From<Shadow> for BoxShadow {
    fn from(shadow: Shadow) -> Self {
        BoxShadow::Custom(shadow)
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    const W: usize = 80;

    /// `widget` laid out in the middle of a white picture.
    fn painted(widget: &dyn Widget) -> Vec<u32> {
        let text = Text::for_tests();
        widget.layout(&text, Point::new(20.0, 20.0), Constraints::tight(Size::new(40.0, 40.0)));
        let mut buf = vec![0xFF_FFFF; W * W];
        widget.paint(&mut Canvas::new(&mut buf, W, W, 1.0, &text), &Input::default());
        buf
    }

    #[test]
    fn switches_still_work_and_styles_do_too() {
        let border = theme::current().border.pack();
        let red = Color::rgb(0xFF0000);
        let edge = |p: &Panel| painted(p)[40 * W + 20];
        assert_eq!(edge(&Panel::new()), 0xFF_FFFF);
        assert_eq!(edge(&Panel::new().border(true)), border);
        assert_eq!(edge(&Panel::new().border_color(red)), 0xFF0000);
        assert_eq!(edge(&Panel::new().border_color(red).border(true)), 0xFF0000);
        assert_eq!(edge(&Panel::new().border_color(red).border(false)), 0xFF_FFFF);
        assert_eq!(edge(&Panel::new().border(Border::all(2.0).color(red)).border_color(Color::rgb(0))), 0xFF0000);
        // `border_color` keeps a border that is already there.
        let left = painted(&Panel::new().border(Border::NONE.left(3.0)).border_color(red));
        assert_eq!([left[40 * W + 22], left[40 * W + 59]], [0xFF0000, 0xFF_FFFF]);
        // The same on the others.
        let stack = painted(&Stack::vertical().border(Border::NONE.bottom(2.0).color(red)));
        assert_eq!([stack[58 * W + 40], stack[20 * W + 40]], [0xFF0000, 0xFF_FFFF]);
        let card = painted(&Card::new().shadow(false).border(Border::all(4.0)).border_color(red));
        assert_eq!([card[40 * W + 23], card[40 * W + 18]], [0xFF0000, 0xFF_FFFF]);
    }

    #[test]
    fn shadows_follow_the_theme() {
        let below = |w: &dyn Widget| painted(w)[62 * W + 40];
        let (none, raised) = (below(&Card::new().shadow(false)), below(&Card::new()));
        assert_eq!(none, 0xFF_FFFF);
        assert!(raised < none);
        assert_eq!(below(&Panel::new().shadow(true)), raised);
        assert_eq!(below(&Stack::vertical().shadow(BoxShadow::Raised)), raised);
        assert_eq!(below(&Panel::new().shadow(Shadow::new(5.0, 0.0, Color::rgb(0x00FF00)))), 0x00FF00);
        let id = override_theme(|t| t.shadow = Shadow::new(5.0, 0.0, Color::rgb(0x0000FF)));
        assert_eq!(below(&Card::new()), 0x0000FF);
        remove_override(id);
        assert_eq!(below(&Card::new()), raised);
    }

    #[test]
    fn dashed_sides() {
        let red = Color::rgb(0xFF0000);
        let row = |b: Border| painted(&Panel::new().radius(0.0).border(b))[59 * W + 20..59 * W + 60].to_vec();
        for b in [Border::all(1.0).dashed().color(red), Border::NONE.bottom(1.0).dashed().color(red)] {
            let row = row(b);
            assert!(row.contains(&0xFF0000) && row.contains(&0xFF_FFFF), "{row:x?}");
            assert_eq!([row[0], row[39]], [0xFF0000; 2], "dashes at both corners");
        }
    }
}
