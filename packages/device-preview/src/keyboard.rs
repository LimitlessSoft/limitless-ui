//! A stand-in for a phone's on-screen keyboard: covers what a real one
//! would, and types.

use limitless_ui::base::geometry::{Point, Rect, Size};
use limitless_ui::prelude::*;

const GAP: f32 = 5.0;
/// Keys don't get wider than this, on tablets.
const WIDEST: f32 = 900.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    Char(char),
    Space,
    Shift,
    /// Letters or symbols.
    Switch,
    Backspace,
    /// A new line, or done with a one-line field.
    Enter,
    Hide,
}

/// Which keys show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub kind: TextKind,
    pub shift: bool,
    pub symbols: bool,
}

impl Keys {
    fn rows(&self) -> Vec<Vec<(Cap, f32)>> {
        let chars = |s: &str| s.chars().map(|c| (Cap::Char(c), 1.0)).collect::<Vec<_>>();
        if self.kind == TextKind::Number {
            let row = |s: &str, last: Cap| chars(s).into_iter().chain([(last, 1.0)]).collect::<Vec<_>>();
            return vec![
                row("123", Cap::Backspace),
                row("456", Cap::Char('-')),
                row("789", Cap::Hide),
                row(",0.", Cap::Enter),
            ];
        }
        let [top, middle, low] = match (self.symbols, self.shift) {
            (true, _) => ["1234567890", "@#$_&-+()/", "*\"':;!?"],
            (false, true) => ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"],
            (false, false) => ["qwertyuiop", "asdfghjkl", "zxcvbnm"],
        };
        let mut low = chars(low);
        low.insert(0, (Cap::Shift, 1.5));
        low.push((Cap::Backspace, 1.5));
        let last = vec![
            (Cap::Switch, 1.5),
            (Cap::Hide, 1.0),
            (Cap::Char(','), 1.0),
            (Cap::Space, 4.0),
            (Cap::Char('.'), 1.0),
            (Cap::Enter, 1.5),
        ];
        vec![chars(top), chars(middle), low, last]
    }

    /// Every key and where it is in `area`.
    pub fn layout(&self, area: Rect) -> Vec<(Cap, Rect)> {
        let rows = self.rows();
        let w = (area.w - GAP).clamp(0.0, WIDEST);
        let x0 = area.x + (area.w - w + GAP) / 2.0;
        let h = (area.h - GAP) / rows.len() as f32;
        let units = rows.iter().map(|row| row.iter().map(|(_, u)| u).sum::<f32>()).fold(0.0, f32::max);
        let unit = w / units;
        let mut out = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let used: f32 = row.iter().map(|(_, u)| u * unit).sum();
            let mut x = x0 + (w - used) / 2.0;
            for (cap, u) in row {
                let at = Point::new(x, area.y + GAP + i as f32 * h);
                out.push((*cap, Rect::new(at, Size::new(u * unit - GAP, h - GAP))));
                x += u * unit;
            }
        }
        out
    }

    /// What is written on `cap`.
    fn label(&self, cap: Cap) -> String {
        match cap {
            Cap::Char(c) => c.to_string(),
            Cap::Space => String::new(),
            Cap::Shift => "shift".into(),
            Cap::Switch => if self.symbols { "abc" } else { "?123" }.into(),
            Cap::Backspace => "del".into(),
            Cap::Enter if self.many_lines() => "enter".into(),
            Cap::Enter => "done".into(),
            Cap::Hide => "hide".into(),
        }
    }

    pub fn many_lines(&self) -> bool {
        matches!(self.kind, TextKind::Lines | TextKind::Code)
    }

    /// Draw the keys in `area`; `pressed` is where the pointer is held.
    pub fn paint(&self, canvas: &mut Canvas, area: Rect, pressed: Option<Point>) {
        let theme = theme::current();
        for (cap, r) in self.layout(area) {
            let held = pressed.is_some_and(|p| r.contains(p));
            let on = cap == Cap::Shift && self.shift;
            let (color, ink) = match cap {
                _ if on => (theme.accent, theme.on_accent),
                _ if held => (theme.button_pressed, theme.on_button),
                Cap::Char(_) | Cap::Space => (theme.button, theme.on_button),
                _ => (theme.hover, theme.text),
            };
            canvas.fill_rounded_rect(r, 6.0, color);
            let label = self.label(cap);
            let size = if label.chars().count() > 1 { 12.0 } else { 19.0 };
            let used = canvas.text().measure(&label, size);
            let at = Point::new(r.x + (r.w - used.w) / 2.0, r.y + (r.h - used.h) / 2.0);
            canvas.draw_text(&label, at, size, ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_fit_and_do_not_overlap() {
        let area = Rect::new(Point::new(20.0, 500.0), Size::new(360.0, 260.0));
        for kind in [TextKind::Line, TextKind::Number] {
            for symbols in [false, true] {
                let keys = Keys { kind, shift: false, symbols }.layout(area);
                for (i, (cap, r)) in keys.iter().enumerate() {
                    assert!(r.x >= area.x && r.x + r.w <= area.x + area.w + 0.1, "{cap:?} {r:?}");
                    assert!(r.y >= area.y && r.y + r.h <= area.y + area.h + 0.1, "{cap:?} {r:?}");
                    let center = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
                    assert!(keys.iter().enumerate().all(|(j, (_, other))| i == j || !other.contains(center)));
                }
            }
        }
    }
}
