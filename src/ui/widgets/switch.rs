use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};

const TRACK_W: f32 = 36.0;
const TRACK_H: f32 = 20.0;
/// Bigger track when the knob carries icons, so they stay readable.
const ICON_TRACK_W: f32 = 46.0;
const ICON_TRACK_H: f32 = 26.0;
/// Gap between the knob and the track's edge.
const KNOB_INSET: f32 = 3.0;
/// Gap between the track and the label.
const LABEL_GAP: f32 = 10.0;
/// Gap between the track and the content on either side of it.
const SIDE_GAP: f32 = 8.0;
const ICON_SIZE: f32 = 16.0;
const ANIMATION: Duration = Duration::from_millis(140);

type ChangeFn = Box<dyn FnMut(&Switch, bool)>;

/// An on/off toggle with a label. Clicking anywhere on it flips it.
///
/// ```ignore
/// let dark = Switch::new("Dark theme").on(true);
/// dark.on_change(|_, on| println!("dark: {on}"));
/// ```
///
/// It can show an icon or text on each side of the track, for the off
/// state (left) and the on state (right). The active side is drawn in the
/// text color, the other dimmed; clicking a side picks that state.
///
/// ```ignore
/// let theme = Switch::new("").sides(Icon::Sun, Icon::Moon);
/// let view = Switch::new("View").sides("List", "Grid");
/// ```
///
/// The knob itself can carry an icon too, showing the current state:
/// `.knob_icons(Icon::Sun, Icon::Moon)`. Sides and knob icons can be mixed.
///
/// Cloning gives another handle to the same switch, not a copy.
#[derive(Clone)]
pub struct Switch(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    text: RefCell<String>,
    on: Cell<bool>,
    on_change: RefCell<Option<ChangeFn>>,
    /// Knob animation in progress: when it started and where the knob was
    /// (0 = off side, 1 = on side).
    animation: Cell<Option<(Instant, f32)>>,
    /// Label height from the last layout.
    label_h: Cell<f32>,
    /// Shown left (off) and right (on) of the track.
    sides: RefCell<(Option<SwitchSide>, Option<SwitchSide>)>,
    /// Drawn on the knob when off / on.
    knob_icons: Cell<Option<(Icon, Icon)>>,
    /// Sizes of the two sides from the last layout.
    side_sizes: Cell<(Size, Size)>,
}

/// What a `Switch` shows beside its track: an icon or some text.
/// `Icon`s, `&str`s and `String`s convert into it.
#[derive(Clone, Debug, PartialEq)]
pub enum SwitchSide {
    Icon(Icon),
    Text(String),
}

impl From<Icon> for SwitchSide {
    fn from(icon: Icon) -> Self {
        SwitchSide::Icon(icon)
    }
}

impl From<&str> for SwitchSide {
    fn from(text: &str) -> Self {
        SwitchSide::Text(text.into())
    }
}

impl From<String> for SwitchSide {
    fn from(text: String) -> Self {
        SwitchSide::Text(text)
    }
}

impl Switch {
    pub fn new(text: impl Into<String>) -> Self {
        Switch(Rc::new(Inner {
            base: WidgetBase::default(),
            text: RefCell::new(text.into()),
            on: Cell::new(false),
            on_change: RefCell::new(None),
            animation: Cell::new(None),
            label_h: Cell::new(0.0),
            sides: RefCell::new((None, None)),
            knob_icons: Cell::new(None),
            side_sizes: Cell::new((Size::default(), Size::default())),
        }))
    }

    /// Start on or off (default off), without animating or calling `on_change`.
    pub fn on(self, on: bool) -> Self {
        self.0.on.set(on);
        self
    }

    /// Show `off` left of the track and `on` right of it, e.g.
    /// `.sides(Icon::Sun, Icon::Moon)` or `.sides("Off", "On")`.
    pub fn sides(self, off: impl Into<SwitchSide>, on: impl Into<SwitchSide>) -> Self {
        *self.0.sides.borrow_mut() = (Some(off.into()), Some(on.into()));
        self
    }

    /// Draw `off` on the knob while off and `on` while on, e.g.
    /// `.knob_icons(Icon::Sun, Icon::Moon)`. Makes the switch a bit bigger.
    pub fn knob_icons(self, off: Icon, on: Icon) -> Self {
        self.0.knob_icons.set(Some((off, on)));
        self
    }

    /// Track size: bigger with knob icons.
    fn track_size(&self) -> Size {
        if self.0.knob_icons.get().is_some() {
            Size::new(ICON_TRACK_W, ICON_TRACK_H)
        } else {
            Size::new(TRACK_W, TRACK_H)
        }
    }

    pub fn is_on(&self) -> bool {
        self.0.on.get()
    }

    /// Turn on or off. Calls `on_change` if the state actually changes.
    pub fn set_on(&self, on: bool) {
        if on == self.is_on() {
            return;
        }
        let from = self.knob();
        self.0.on.set(on);
        self.0.animation.set(Some((Instant::now(), from)));
        self.fire();
    }

    pub fn toggle(&self) {
        self.set_on(!self.is_on());
    }

    /// What to do when flipped. Gets this switch and the new state.
    pub fn on_change(&self, f: impl FnMut(&Switch, bool) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    pub fn text(&self) -> String {
        self.0.text.borrow().clone()
    }

    pub fn set_text(&self, text: impl Into<String>) {
        *self.0.text.borrow_mut() = text.into();
    }

    fn fire(&self) {
        // Take the handler out while it runs, so it may call `on_change` itself.
        let Some(mut f) = self.0.on_change.borrow_mut().take() else {
            return;
        };
        f(self, self.is_on());
        let mut slot = self.0.on_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// Where the knob is: 0 = off side, 1 = on side, in between while moving.
    fn knob(&self) -> f32 {
        let target = if self.is_on() { 1.0 } else { 0.0 };
        let Some((start, from)) = self.0.animation.get() else {
            return target;
        };
        let t = start.elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
        if t >= 1.0 {
            self.0.animation.set(None);
            return target;
        }
        request_frame();
        from + (target - from) * ease_out(t)
    }
}

impl Widget for Switch {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font = theme::current().font_size;
        let label = text.measure(&self.0.text.borrow(), font);
        self.0.label_h.set(label.h);
        let measure = |side: &Option<SwitchSide>| match side {
            None => Size::default(),
            Some(SwitchSide::Icon(_)) => Size::new(ICON_SIZE, ICON_SIZE),
            Some(SwitchSide::Text(t)) => text.measure(t, font),
        };
        let (off, on) = {
            let sides = self.0.sides.borrow();
            (measure(&sides.0), measure(&sides.1))
        };
        self.0.side_sizes.set((off, on));

        let gap = |w: f32, g: f32| if w > 0.0 { w + g } else { 0.0 };
        let track = self.track_size();
        let w = gap(off.w, SIDE_GAP) + track.w + gap(on.w, SIDE_GAP) + gap(label.w, LABEL_GAP);
        let h = label.h.max(track.h).max(off.h).max(on.h);
        let size = constraints.constrain(Size::new(w, h));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        let parts = self.parts();
        let hover = input.mouse.is_some_and(|p| self.rect().contains(p));
        let knob = self.knob();

        let off = if hover { theme.hover } else { theme.border };
        let on = if hover { theme.switch_on_hover } else { theme.switch_on };
        let color = if knob > 0.5 { on } else { off };
        let knob_color = if knob > 0.5 { theme.switch_knob_on } else { theme.on_accent };
        let track = parts.track;
        if self.has_focus() {
            let ring = track.inset(-3.0);
            canvas.fill_rounded_rect(ring, ring.h / 2.0, theme.accent);
            let gap = track.inset(-1.5);
            canvas.fill_rounded_rect(gap, gap.h / 2.0, theme.background);
        }
        canvas.fill_rounded_rect(track, track.h / 2.0, color);

        let d = track.h - 2.0 * KNOB_INSET;
        let travel = track.w - 2.0 * KNOB_INSET - d;
        let dot = Rect::new(
            Point::new(track.x + KNOB_INSET + travel * knob, track.y + KNOB_INSET),
            Size::new(d, d),
        );
        canvas.fill_rounded_rect(dot, d / 2.0, knob_color);
        if let Some((off_icon, on_icon)) = self.0.knob_icons.get() {
            // Swaps halfway; colored like the track it sits on.
            let (icon, tint) = if knob > 0.5 {
                (on_icon, theme.switch_on)
            } else {
                (off_icon, theme.text_dim)
            };
            icons::draw(canvas, icon, dot.inset(d * 0.2), tint);
        }

        // The active side in full text color, the other dimmed.
        let sides = self.0.sides.borrow();
        let active = |is_on_side: bool| {
            if (knob > 0.5) == is_on_side {
                theme.text
            } else {
                theme.text_dim
            }
        };
        for (side, area, is_on_side) in [(&sides.0, parts.off, false), (&sides.1, parts.on, true)] {
            match side {
                Some(SwitchSide::Icon(icon)) => icons::draw(canvas, *icon, area, active(is_on_side)),
                Some(SwitchSide::Text(t)) => {
                    canvas.draw_text(t, area.origin(), theme.font_size, active(is_on_side))
                }
                None => {}
            }
        }

        canvas.draw_text(&self.0.text.borrow(), parts.label.origin(), theme.font_size, theme.text);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if !(rect.contains(press) && rect.contains(release)) {
            return;
        }
        // A side picks its state; anywhere else flips.
        let parts = self.parts();
        let hit = |r: Rect| r.w > 0.0 && r.contains(press) && r.contains(release);
        let switch = self.clone();
        if hit(parts.off) {
            out.push(Box::new(move || switch.set_on(false)));
        } else if hit(parts.on) {
            out.push(Box::new(move || switch.set_on(true)));
        } else {
            out.push(Box::new(move || switch.toggle()));
        }
    }

    /// Space flips it (once focused with Tab).
    fn key(&self, key: &Key) -> bool {
        let space = *key == Key::Text(" ".into());
        if space {
            self.toggle();
        }
        space
    }

    fn focusable(&self) -> bool {
        true
    }
}

/// Where each part of a switch sits, from its rect and last layout.
struct Parts {
    off: Rect,
    track: Rect,
    on: Rect,
    label: Rect,
}

impl Switch {
    fn parts(&self) -> Parts {
        let rect = self.rect();
        let (off, on) = self.0.side_sizes.get();
        let centered = |x: f32, size: Size| {
            Rect::new(Point::new(x, rect.y + (rect.h - size.h) / 2.0), size)
        };
        let mut x = rect.x;
        let off_rect = centered(x, off);
        if off.w > 0.0 {
            x += off.w + SIDE_GAP;
        }
        let track_size = self.track_size();
        let track = centered(x, track_size);
        x += track_size.w;
        if on.w > 0.0 {
            x += SIDE_GAP;
        }
        let on_rect = centered(x, on);
        x += on.w + LABEL_GAP;
        let label_h = self.0.label_h.get();
        let label = centered(x, Size::new((rect.x + rect.w - x).max(0.0), label_h));
        Parts {
            off: off_rect,
            track,
            on: on_rect,
            label,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::Switch;

    #[test]
    fn clicking_a_side_picks_its_state() {
        use crate::prelude::*;
        let Ok(text) = Text::load_default() else { return };
        let switch = Switch::new("").sides("Off", "On").on(true);
        switch.layout(&text, Point::ZERO, Constraints::loose(Size::new(400.0, 100.0)));
        let click = |x: f32| {
            let p = Point::new(x, 10.0);
            let mut out = Vec::new();
            switch.click(p, p, &mut out);
            out.into_iter().for_each(|a| a());
        };
        click(2.0); // on "Off"
        assert!(!switch.is_on());
        click(2.0); // again: stays off
        assert!(!switch.is_on());
        click(switch.rect().w - 2.0); // on "On"
        assert!(switch.is_on());
    }

    #[test]
    fn toggling_flips_and_reports_changes_only() {
        let seen = Rc::new(Cell::new(0));
        let switch = Switch::new("x").on(true);
        let s = seen.clone();
        switch.on_change(move |_, on| s.set(s.get() + if on { 10 } else { 1 }));

        switch.set_on(true); // no change: no call
        assert_eq!(seen.get(), 0);
        switch.toggle();
        assert!(!switch.is_on());
        assert_eq!(seen.get(), 1);
        switch.toggle();
        assert_eq!(seen.get(), 11);
    }
}
