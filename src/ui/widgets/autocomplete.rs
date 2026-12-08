use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Cursor, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::editor::Editor;

/// Horizontal padding of a suggestion's text.
const PAD_X: f32 = 12.0;
/// Space around the rows inside the open list, and between it and the box.
const LIST_PAD: f32 = 4.0;
/// Each row's vertical padding in the open list.
const ITEM_PAD_Y: f32 = 6.0;

type ChangeFn = Box<dyn FnMut(&AutoComplete)>;
type PickFn = Box<dyn FnMut(&AutoComplete, &str)>;

/// A one-line text input that suggests completions as you type.
///
/// ```ignore
/// let fruit = AutoComplete::new(["Apple", "Apricot", "Banana", "Cherry"])
///     .placeholder("Fruit");
/// fruit.on_pick(|_, picked| println!("picked {picked}"));
/// fruit.on_change(|fruit| println!("typed {}", fruit.text()));
/// ```
///
/// Suggestions containing the typed text (ignoring case) show in a list
/// under the box, those starting with it first. Up/Down move through them,
/// Enter or Tab puts the highlighted one in the box, Escape closes the
/// list. Down opens it again.
///
/// Cloning gives another handle to the same box, not a copy.
#[derive(Clone)]
pub struct AutoComplete(Rc<Inner>);

struct Inner {
    editor: Editor,
    suggestions: RefCell<Vec<String>>,
    /// Suggestions matching the current text, best first: (index into
    /// `suggestions`, byte range of the match in it).
    matches: RefCell<Vec<(usize, std::ops::Range<usize>)>>,
    /// Characters to type before suggestions show.
    min_chars: Cell<usize>,
    /// Rows the open list shows before it scrolls.
    max_visible: Cell<usize>,
    on_change: RefCell<Option<ChangeFn>>,
    on_pick: RefCell<Option<PickFn>>,
    /// The suggestion list, shown in the window's popup layer while open.
    list: List,
}

impl Default for AutoComplete {
    fn default() -> Self {
        Self::new(Vec::<String>::new())
    }
}

impl AutoComplete {
    pub fn new<S: Into<String>>(suggestions: impl IntoIterator<Item = S>) -> Self {
        let inner = Rc::new_cyclic(|me: &Weak<Inner>| Inner {
            editor: Editor::new(false, 1),
            suggestions: RefCell::new(suggestions.into_iter().map(Into::into).collect()),
            matches: RefCell::new(Vec::new()),
            min_chars: Cell::new(1),
            max_visible: Cell::new(8),
            on_change: RefCell::new(None),
            on_pick: RefCell::new(None),
            list: List(Rc::new(ListInner {
                base: WidgetBase::default(),
                owner: me.clone(),
                highlighted: Cell::new(0),
                scroll: Cell::new(0.0),
                reveal: Cell::new(false),
                item_height: Cell::new(0.0),
            })),
        });
        let weak = Rc::downgrade(&inner);
        inner.editor.set_on_change(Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                AutoComplete(inner).edited();
            }
        }));
        AutoComplete(inner)
    }

    /// Width in logical pixels (default 220).
    pub fn width(self, width: f32) -> Self {
        self.0.editor.set_width(width);
        self
    }

    /// Grey hint shown while the box is empty and not focused.
    pub fn placeholder(self, text: impl Into<String>) -> Self {
        self.0.editor.set_placeholder(text.into());
        self
    }

    /// How many characters to type before suggestions show (default 1;
    /// 0 shows them all when Down is pressed in an empty box).
    pub fn min_chars(self, n: usize) -> Self {
        self.0.min_chars.set(n);
        self
    }

    /// How many rows the list shows before it scrolls (default 8).
    pub fn max_visible(self, rows: usize) -> Self {
        self.0.max_visible.set(rows.max(1));
        self
    }

    pub fn text(&self) -> String {
        self.0.editor.text()
    }

    /// Replace the text (newlines are dropped), caret at the end. Does not
    /// call `on_change` or open the list.
    pub fn set_text(&self, text: impl Into<String>) {
        self.0.editor.set_text(text.into());
        self.0.editor.caret_to_end();
        self.refilter();
    }

    pub fn suggestions(&self) -> Vec<String> {
        self.0.suggestions.borrow().clone()
    }

    /// Replace the suggestions. An open list updates to match.
    pub fn set_suggestions<S: Into<String>>(&self, suggestions: impl IntoIterator<Item = S>) {
        *self.0.suggestions.borrow_mut() = suggestions.into_iter().map(Into::into).collect();
        self.refilter();
        if self.0.matches.borrow().is_empty() {
            self.close();
        }
    }

    /// The suggestions matching the current text, in the order shown.
    pub fn matches(&self) -> Vec<String> {
        let all = self.0.suggestions.borrow();
        self.0.matches.borrow().iter().map(|(i, _)| all[*i].clone()).collect()
    }

    /// What to do after the user edits the text. The function gets this box.
    pub fn on_change(&self, f: impl FnMut(&AutoComplete) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    /// What to do after the user picks a suggestion. The function gets
    /// this box and the suggestion (already put in the box).
    pub fn on_pick(&self, f: impl FnMut(&AutoComplete, &str) + 'static) {
        *self.0.on_pick.borrow_mut() = Some(Box::new(f));
    }

    /// Whether the suggestion list is showing.
    pub fn is_open(&self) -> bool {
        self.find_window()
            .is_some_and(|w| w.is_popup(self.0.list.base()))
    }

    /// Show the suggestion list, if anything matches.
    pub fn open(&self) {
        if self.0.matches.borrow().is_empty() {
            return;
        }
        let Some(window) = self.find_window() else {
            return;
        };
        if !self.is_open() {
            window.open_popup(&self.0.list);
        }
    }

    pub fn close(&self) {
        if self.is_open() {
            self.window().close_popup();
        }
    }

    /// Recompute `matches` from the text, highlighting the first one.
    fn refilter(&self) {
        let text = self.0.editor.text();
        let mut found = Vec::new();
        if text.chars().count() >= self.0.min_chars.get() {
            let all = self.0.suggestions.borrow();
            found.extend(
                all.iter()
                    .enumerate()
                    .filter_map(|(i, s)| find_ignore_case(s, &text).map(|r| (i, r))),
            );
            // Matches at the start first; stable, so otherwise in given order.
            found.sort_by_key(|(_, r)| r.start != 0);
            // Nothing left to complete: the text already is the only match.
            if found.len() == 1 && all[found[0].0] == text {
                found.clear();
            }
        }
        *self.0.matches.borrow_mut() = found;
        let list = &self.0.list.0;
        list.highlighted.set(0);
        list.scroll.set(0.0);
        list.reveal.set(true);
    }

    /// The user changed the text.
    fn edited(&self) {
        self.refilter();
        if self.0.matches.borrow().is_empty() {
            self.close();
        } else {
            self.open();
        }
        // Take the handler out while it runs, so it may call `on_change` itself.
        let Some(mut f) = self.0.on_change.borrow_mut().take() else {
            return;
        };
        f(self);
        let mut slot = self.0.on_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// Put match number `index` in the box because the user picked it.
    fn pick(&self, index: usize) {
        let picked = {
            let matches = self.0.matches.borrow();
            let Some((i, _)) = matches.get(index) else {
                return;
            };
            self.0.suggestions.borrow()[*i].clone()
        };
        self.close();
        self.set_text(picked.clone());
        self.focus();
        let Some(mut f) = self.0.on_pick.borrow_mut().take() else {
            return;
        };
        f(self, &picked);
        let mut slot = self.0.on_pick.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// Move the highlight by `by` rows, stopping at the ends.
    fn step(&self, by: isize) {
        let len = self.0.matches.borrow().len();
        if len == 0 {
            return;
        }
        let list = &self.0.list.0;
        let next = (list.highlighted.get() as isize + by).clamp(0, len as isize - 1);
        list.highlighted.set(next as usize);
        list.reveal.set(true);
    }
}

/// Byte range of the first place `needle` occurs in `hay`, ignoring case.
fn find_ignore_case(hay: &str, needle: &str) -> Option<std::ops::Range<usize>> {
    if needle.is_empty() {
        return Some(0..0);
    }
    let lower = |c: char| c.to_lowercase();
    hay.char_indices().find_map(|(start, _)| {
        let mut rest = hay[start..].char_indices();
        let mut end = start;
        for n in needle.chars() {
            let (i, h) = rest.next()?;
            if !lower(h).eq(lower(n)) {
                return None;
            }
            end = start + i + h.len_utf8();
        }
        Some(start..end)
    })
}

impl Widget for AutoComplete {
    fn base(&self) -> &WidgetBase {
        &self.0.editor.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        self.0.editor.layout(text, origin, constraints)
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        self.0.editor.paint(canvas, self.has_focus() || self.is_open());
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if rect.contains(press) && rect.contains(release) {
            let this = self.clone();
            out.push(Box::new(move || {
                this.focus();
                this.0.editor.place_caret(release);
            }));
        }
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        self.rect().contains(at).then_some(Cursor::Text)
    }

    fn key(&self, key: &Key) -> bool {
        let open = self.is_open();
        let page = self.0.max_visible.get() as isize;
        match key {
            Key::Down if open => self.step(1),
            Key::Up if open => self.step(-1),
            Key::PageDown if open => self.step(page),
            Key::PageUp if open => self.step(-page),
            Key::Enter | Key::Tab if open => self.pick(self.0.list.0.highlighted.get()),
            Key::Down => {
                self.refilter();
                self.open();
            }
            _ => return self.0.editor.key(key),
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

/// The open suggestion list: lives in the window's popup layer.
#[derive(Clone)]
struct List(Rc<ListInner>);

struct ListInner {
    base: WidgetBase,
    owner: Weak<Inner>,
    /// The row under the pointer or picked with the arrow keys.
    highlighted: Cell<usize>,
    /// How far the rows are scrolled up, in logical pixels.
    scroll: Cell<f32>,
    /// Scroll `highlighted` into view on the next layout.
    reveal: Cell<bool>,
    item_height: Cell<f32>,
}

impl List {
    fn owner(&self) -> Option<AutoComplete> {
        self.0.owner.upgrade().map(AutoComplete)
    }

    /// The area the rows scroll inside.
    fn view(&self) -> Rect {
        self.rect().inset(LIST_PAD)
    }

    fn item_at(&self, p: Point) -> Option<usize> {
        let view = self.view();
        if !view.contains(p) {
            return None;
        }
        let i = ((p.y - view.y + self.0.scroll.get()) / self.0.item_height.get()) as usize;
        let len = self.owner()?.0.matches.borrow().len();
        (i < len).then_some(i)
    }

    fn max_scroll(&self, len: usize) -> f32 {
        (len as f32 * self.0.item_height.get() - self.view().h).max(0.0)
    }
}

impl Widget for List {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// list places itself under (or over) its box within it.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let Some(owner) = self.owner().filter(|o| o.is_visible()) else {
            self.0.base.set_rect(Rect::default());
            return Size::default();
        };
        let item_h = text.line_height(theme::current().font_size) + 2.0 * ITEM_PAD_Y;
        self.0.item_height.set(item_h);
        let len = owner.0.matches.borrow().len();
        let area = Rect::new(origin, constraints.max);
        let anchor = owner.rect();

        let rows = len.min(owner.0.max_visible.get());
        let want = rows as f32 * item_h + 2.0 * LIST_PAD;
        let below = area.y + area.h - (anchor.y + anchor.h) - LIST_PAD;
        let above = anchor.y - area.y - LIST_PAD;
        let (y, h) = if want <= below || below >= above {
            (anchor.y + anchor.h + LIST_PAD, want.min(below.max(0.0)))
        } else {
            let h = want.min(above.max(0.0));
            (anchor.y - LIST_PAD - h, h)
        };
        let w = anchor.w.min(area.w);
        let x = anchor.x.min(area.x + area.w - w).max(area.x);
        self.0.base.set_rect(Rect::new(Point::new(x, y), Size::new(w, h)));

        if self.0.reveal.replace(false) {
            let view = self.view().h;
            let top = self.0.highlighted.get() as f32 * item_h;
            let s = self.0.scroll.get();
            if top < s {
                self.0.scroll.set(top);
            } else if top + item_h > s + view {
                self.0.scroll.set(top + item_h - view);
            }
        }
        self.0.scroll.set(self.0.scroll.get().clamp(0.0, self.max_scroll(len)));
        Size::new(w, h)
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let Some(owner) = self.owner() else {
            return;
        };
        let t = theme::current();
        let rect = self.rect();
        if rect.h <= 0.0 {
            return;
        }
        if let Some(i) = input.mouse.and_then(|p| self.item_at(p)) {
            self.0.highlighted.set(i);
        }
        canvas.fill_rounded_rect(rect, t.radius, t.border);
        canvas.fill_rounded_rect(rect.inset(1.0), t.radius - 1.0, t.surface);

        let view = self.view();
        let item_h = self.0.item_height.get();
        let scroll = self.0.scroll.get();
        let font = t.font_size;
        let text_h = canvas.text().line_height(font);
        let all = owner.0.suggestions.borrow();
        let matches = owner.0.matches.borrow();
        canvas.with_clip(view, |canvas| {
            for (row, (i, range)) in matches.iter().enumerate() {
                let y = view.y + row as f32 * item_h - scroll;
                if y + item_h < view.y || y > view.y + view.h {
                    continue;
                }
                let bounds = Rect::new(Point::new(view.x, y), Size::new(view.w, item_h));
                if row == self.0.highlighted.get() {
                    canvas.fill_rounded_rect(bounds, (t.radius - LIST_PAD).max(2.0), t.hover);
                }
                // The suggestion in three parts, the matched one in the accent color.
                let s = &all[*i];
                let mut x = view.x + PAD_X - LIST_PAD;
                let ty = y + (item_h - text_h) / 2.0;
                for (part, color) in [
                    (&s[..range.start], t.text),
                    (&s[range.clone()], t.accent),
                    (&s[range.end..], t.text),
                ] {
                    if part.is_empty() {
                        continue;
                    }
                    canvas.draw_text(part, Point::new(x, ty), font, color);
                    x += canvas.text().measure(part, font).w;
                }
            }
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let (Some(a), Some(b)) = (self.item_at(press), self.item_at(release)) else {
            return;
        };
        if a == b {
            if let Some(owner) = self.owner() {
                out.push(Box::new(move || owner.pick(b)));
            }
        }
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        if !self.rect().contains(at) {
            return false;
        }
        // Clamped on the next layout.
        self.0.scroll.set((self.0.scroll.get() - delta).max(0.0));
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::find_ignore_case;
    use crate::prelude::*;

    fn type_text(w: &AutoComplete, s: &str) {
        for c in s.chars() {
            w.key(&Key::Text(c.to_string()));
        }
    }

    #[test]
    fn finds_ignoring_case() {
        assert_eq!(find_ignore_case("Banana", "NAN"), Some(2..5));
        assert_eq!(find_ignore_case("Äpfel", "äp"), Some(0..3));
        assert_eq!(find_ignore_case("abc", "x"), None);
        assert_eq!(find_ignore_case("ab", "abc"), None);
    }

    #[test]
    fn matches_at_the_start_come_first() {
        let ac = AutoComplete::new(["Pineapple", "Apple", "Grape", "Apricot"]);
        ac.set_text("ap");
        assert_eq!(ac.matches(), ["Apple", "Apricot", "Pineapple", "Grape"]);
        ac.set_text("");
        assert!(ac.matches().is_empty(), "min_chars is 1");
        let ac = AutoComplete::new(["a", "b"]).min_chars(0);
        ac.set_text("");
        assert_eq!(ac.matches(), ["a", "b"]);
    }

    #[test]
    fn typing_opens_and_enter_picks() {
        let window = Window::new("test");
        let ac = AutoComplete::new(["Apple", "Apricot", "Banana"]);
        window.add(&ac);
        let picked = Rc::new(RefCell::new(String::new()));
        let seen = picked.clone();
        ac.on_pick(move |_, s| *seen.borrow_mut() = s.to_string());

        type_text(&ac, "ap");
        assert!(ac.is_open());
        ac.key(&Key::Down);
        ac.key(&Key::Enter);
        assert!(!ac.is_open());
        assert_eq!(ac.text(), "Apricot");
        assert_eq!(*picked.borrow(), "Apricot");

        // Nothing matches: the list closes.
        type_text(&ac, "zz");
        assert!(!ac.is_open());
        assert!(!ac.key(&Key::Enter), "Enter with no list is not used");
    }
}
