//! Keeping an on-screen keyboard and the focused text field in step.
//!
//! A keyboard doesn't press keys: it edits a copy of the text around the
//! caret (to correct, complete and swipe words) and reports what became of
//! it. `Session` hands out those copies, turns each report into the `Key`
//! that makes the same change in the field, and tells when the field has
//! moved on and the keyboard needs a new copy.
//!
//! The keyboard runs on its own time, so a report may be about a copy that
//! has been replaced since. Every copy has a number for that.

use std::collections::VecDeque;
use std::ops::Range;

use crate::base::geometry::Rect;
use crate::ui::widget::{Key, TextEdit, TextInput, TextKind, Widget};
use crate::ui::window::Window;

/// How much text around the selection a copy holds, in bytes.
const BEFORE: usize = 1000;
const AFTER: usize = 500;
/// A caret this close to the start of a copy that isn't the start of the
/// text needs a new one, or Backspace would run out of text.
const NEAR_START: usize = 16;
/// Replaced copies remembered, for late reports about them.
const KEPT: usize = 8;

/// The text a keyboard has: the part of the field's from byte `offset` on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Copy {
    offset: usize,
    pub(crate) text: String,
    /// In bytes of `text`.
    selection: Range<usize>,
}

impl Copy {
    fn of(input: &TextInput) -> Copy {
        let (text, sel) = (&input.text, &input.selection);
        let mut from = sel.start.saturating_sub(BEFORE);
        while !text.is_char_boundary(from) {
            from -= 1;
        }
        let mut to = (sel.end + AFTER).min(text.len());
        while !text.is_char_boundary(to) {
            to += 1;
        }
        Copy { offset: from, text: text[from..to].to_string(), selection: sel.start - from..sel.end - from }
    }

    /// The selection the way Java and UIKit count, in UTF-16 units.
    pub(crate) fn selection_utf16(&self) -> (usize, usize) {
        let units = |to: usize| self.text[..to].encode_utf16().count();
        (units(self.selection.start), units(self.selection.end))
    }

    /// Whether this is still what `input` has around its caret.
    fn matches(&self, input: &TextInput) -> bool {
        let end = self.offset + self.text.len();
        input.text.get(self.offset..end) == Some(self.text.as_str())
            && input.selection == (self.offset + self.selection.start..self.offset + self.selection.end)
            && (self.offset == 0 || self.selection.start >= NEAR_START)
            && (end == input.text.len() || self.selection.end < self.text.len())
    }

    /// The key that turns this copy into `new`, if they differ.
    fn key_to(&self, new: &Copy) -> Option<Key> {
        let (old_sel, new_sel) = (&self.selection, &new.selection);
        // What differs lies between what both start with and both end with.
        // Of several ways to see it ("aa" grew an "a"), take the one at the
        // caret.
        let limit = old_sel.start.min(new_sel.start);
        let from = self
            .text
            .char_indices()
            .zip(new.text.chars())
            .take_while(|((at, a), b)| *at < limit && a == b)
            .last()
            .map_or(0, |((at, c), _)| at + c.len_utf8());
        let (old, new_part) = (&self.text[from..], &new.text[from..]);
        let same_end: usize =
            old.chars().rev().zip(new_part.chars().rev()).take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum();
        let range = from..self.text.len() - same_end;
        let text = &new_part[..new_part.len() - same_end];

        let caret_after = from + text.len();
        let plain = new_sel.is_empty() && new_sel.start == caret_after;
        if text.is_empty() && range.is_empty() && old_sel == new_sel {
            return None;
        }
        // Typing and Backspace go in as such, for fields that do more on
        // them (indent, close brackets).
        if plain && range == *old_sel && !text.is_empty() {
            return Some(if text == "\n" { Key::Enter } else { Key::Text(text.to_string()) });
        }
        let one_before =
            old_sel.is_empty() && range.end == old_sel.end && self.text[range.clone()].chars().count() == 1;
        if plain && text.is_empty() && (one_before || (range == *old_sel && !range.is_empty())) {
            return Some(Key::Backspace);
        }
        let at = |i: usize| self.offset + i;
        Some(Key::Edit(TextEdit {
            range: at(range.start)..at(range.end),
            text: text.to_string(),
            selection: at(new_sel.start)..at(new_sel.end),
        }))
    }
}

/// What the keyboard and the field told each other so far.
#[derive(Default)]
pub(crate) struct Session {
    /// The copies handed out, newest last, each as last reported back.
    copies: VecDeque<(i32, Copy)>,
    count: i32,
}

impl Session {
    /// A new copy for the keyboard, and its number.
    pub(crate) fn hand_out(&mut self, input: &TextInput) -> (i32, &Copy) {
        self.count = self.count.wrapping_add(1);
        if self.copies.len() == KEPT {
            self.copies.pop_front();
        }
        self.copies.push_back((self.count, Copy::of(input)));
        let (number, copy) = self.copies.back().unwrap();
        (*number, copy)
    }

    /// Forget every copy: another field has focus.
    fn clear(&mut self) {
        self.copies.clear();
    }

    /// Whether the keyboard has what is in the field.
    pub(crate) fn in_step(&self, input: &TextInput) -> bool {
        self.copies.back().is_some_and(|(_, copy)| copy.matches(input))
    }

    /// The keyboard made `text` of copy `number`, with `start..end` (UTF-16
    /// units) selected. Returns the key to send to the field.
    pub(crate) fn report(&mut self, number: i32, text: String, start: usize, end: usize) -> Option<Key> {
        let latest = self.copies.back()?.0 == number;
        let (_, copy) = self.copies.iter_mut().find(|(n, _)| *n == number)?;
        let (start, end) = (from_utf16(&text, start), from_utf16(&text, end));
        let new = Copy { offset: copy.offset, text, selection: start.min(end)..start.max(end) };
        let key = copy.key_to(&new);
        *copy = new;
        // The field changed meanwhile: what was typed still counts, but
        // places in the text no longer do.
        key.filter(|key| latest || !matches!(key, Key::Edit(_)))
    }
}

/// What the keyboard has to do to keep up with the window.
#[derive(Debug, PartialEq)]
pub(crate) enum Follow {
    Nothing,
    /// Go away: nothing that takes text has the focus any more.
    Close,
    Edit(Edit),
}

/// A copy for the keyboard to edit from now on.
#[derive(Debug, PartialEq)]
pub(crate) struct Edit {
    pub(crate) number: i32,
    pub(crate) text: String,
    /// What is selected, in UTF-16 units.
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) kind: TextKind,
    /// Where the field is, in window coordinates.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub(crate) area: Rect,
    /// Show the keyboard, should it not be there.
    pub(crate) open: bool,
}

/// The widget being typed into with the on-screen keyboard.
#[derive(Default)]
pub(crate) struct Typing {
    session: Session,
    /// The widget, and what kind of text it takes.
    field: Option<(Box<dyn Widget>, TextKind)>,
}

impl Typing {
    /// See what in `window` has the focus now, and what is in it. `tapped`:
    /// it was just tapped, so show the keyboard even if the user closed it
    /// before.
    pub(crate) fn follow(&mut self, window: &Window, tapped: bool) -> Follow {
        let field = window.typing_in().and_then(|w| w.text_input().map(|input| (w, input)));
        let Some((widget, input)) = field else {
            if self.field.take().is_none() {
                return Follow::Nothing;
            }
            self.session.clear();
            return Follow::Close;
        };
        let same =
            self.field.as_ref().is_some_and(|(w, kind)| std::ptr::eq(w.base(), widget.base()) && *kind == input.kind);
        if same && !tapped && self.session.in_step(&input) {
            return Follow::Nothing;
        }
        if !same {
            self.session.clear();
        }
        let (number, copy) = self.session.hand_out(&input);
        let (start, end) = copy.selection_utf16();
        let text = copy.text.clone();
        self.field = Some((widget, input.kind));
        Follow::Edit(Edit { number, text, start, end, kind: input.kind, area: input.area, open: !same || tapped })
    }

    /// Whether there is a field to type into. If not, what the keyboard
    /// still reports comes too late.
    pub(crate) fn active(&self) -> bool {
        self.field.is_some()
    }

    /// See `Session::report`.
    pub(crate) fn report(&mut self, number: i32, text: String, start: usize, end: usize) -> Option<Key> {
        self.session.report(number, text, start, end)
    }
}

/// Byte index of UTF-16 index `at`, clamped into `text`.
fn from_utf16(text: &str, at: usize) -> usize {
    let mut units = 0;
    for (i, c) in text.char_indices() {
        if units >= at {
            return i;
        }
        units += c.len_utf16();
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::container::Container;
    use crate::ui::widgets::{NumberBox, Stack, TextArea, TextBox};

    /// A keyboard on `field`: like the Java side, it edits its own copy.
    struct Keyboard<'a> {
        field: &'a dyn Widget,
        session: Session,
        number: i32,
        text: String,
        /// Characters before the caret.
        caret: usize,
        copies: usize,
    }

    impl<'a> Keyboard<'a> {
        fn on(field: &'a dyn Widget) -> Self {
            let mut k =
                Keyboard { field, session: Session::default(), number: 0, text: String::new(), caret: 0, copies: 0 };
            k.sync();
            k
        }

        /// Take a new copy if the field and ours differ.
        fn sync(&mut self) {
            let input = self.field.text_input().expect("takes text");
            if self.session.in_step(&input) {
                return;
            }
            let (number, copy) = self.session.hand_out(&input);
            self.number = number;
            self.caret = copy.text[..copy.selection.end].chars().count();
            self.text = copy.text.clone();
            self.copies += 1;
        }

        /// Replace the `back` characters before the caret with `s`.
        fn put(&mut self, back: usize, s: &str) {
            self.put_unsynced(back, s);
            self.sync();
        }

        fn put_unsynced(&mut self, back: usize, s: &str) {
            let chars: Vec<char> = self.text.chars().collect();
            let from = self.caret - back;
            self.text =
                chars[..from].iter().copied().chain(s.chars()).chain(chars[self.caret..].iter().copied()).collect();
            self.caret = from + s.chars().count();
            self.report();
        }

        fn move_to(&mut self, caret: usize) {
            self.caret = caret;
            self.report();
            self.sync();
        }

        fn report(&mut self) {
            let units = self.text.chars().take(self.caret).map(char::len_utf16).sum();
            if let Some(key) = self.session.report(self.number, self.text.clone(), units, units) {
                self.field.key(&key);
            }
        }
    }

    #[test]
    fn composes_and_corrects_words() {
        let field = TextBox::new();
        let mut k = Keyboard::on(&field);
        // A word being composed is replaced as a whole on every letter.
        k.put(0, "t");
        k.put(1, "te");
        k.put(2, "teh");
        assert_eq!(field.text(), "teh");
        k.put(3, "the ");
        k.put(0, "čaša 🙂");
        assert_eq!(field.text(), "the čaša 🙂");
        k.put(1, "");
        k.put(1, "");
        assert_eq!(field.text(), "the čaša");
        assert_eq!(k.copies, 1, "in step all along");
    }

    #[test]
    fn edits_in_the_middle_and_moves_the_caret() {
        let field = TextBox::new();
        field.set_text("aa bb");
        let mut k = Keyboard::on(&field);
        k.move_to(1);
        k.put(0, "a");
        assert_eq!(field.text(), "aaa bb");
        k.put(0, "x");
        assert_eq!(field.text(), "aaxa bb", "typed at the caret");
        k.put(2, "");
        assert_eq!(field.text(), "aa bb");
        assert_eq!(k.copies, 1);
    }

    #[test]
    fn follows_a_field_that_does_its_own_thing() {
        let code = TextArea::new().auto_close(true);
        let mut k = Keyboard::on(&code);
        k.put(0, "{");
        assert_eq!(code.text(), "{}");
        k.put(0, "\n");
        assert_eq!(code.text(), "{\n    \n}", "Enter indents");
        k.put(0, "x");
        assert_eq!(code.text(), "{\n    x\n}");

        let number = NumberBox::new();
        let mut k = Keyboard::on(&number);
        k.move_to(1);
        k.put(1, ""); // the 0 it starts with
        k.put(0, "a");
        k.put(0, "4");
        k.put(0, "2");
        assert_eq!(number.text(), "42", "the letter was refused");
    }

    #[test]
    fn a_late_report_still_types() {
        let code = TextArea::new().auto_close(true);
        let mut k = Keyboard::on(&code);
        k.put_unsynced(0, "(");
        // The field added its ")", but the keyboard types on in its old copy.
        let input = code.text_input().unwrap();
        assert!(!k.session.in_step(&input));
        k.session.hand_out(&input);
        k.put_unsynced(0, "a");
        assert_eq!(code.text(), "(a)");
        // Its caret moves are about a text that is gone, though.
        k.caret = 0;
        k.report();
        assert_eq!(code.text_input().unwrap().selection, 2..2);
    }

    #[test]
    fn long_texts_go_in_pieces() {
        let field = TextArea::new();
        field.set_text("č".repeat(5000));
        field.set_selection(5001..5001); // inside a character: moves before it
        let mut k = Keyboard::on(&field);
        assert!(k.text.len() < 1600);
        k.put(0, "x");
        assert_eq!(field.text().find('x'), Some(5000));
        assert_eq!(k.copies, 1);
        // Deleting back to the start of the piece gets the next one.
        for _ in 0..600 {
            k.put(1, "");
        }
        assert_eq!(field.text().chars().count(), 5000 - 599);
        assert_eq!(k.copies, 2);
    }

    #[test]
    fn a_selection_is_replaced() {
        let field = TextBox::new();
        field.set_text("one two");
        field.set_selection(4..7);
        let mut session = Session::default();
        let (number, copy) = session.hand_out(&field.text_input().unwrap());
        assert_eq!(copy.selection_utf16(), (4, 7));
        let key = session.report(number, "one 2".into(), 5, 5).unwrap();
        assert_eq!(key, Key::Text("2".into()));
        field.key(&key);
        assert_eq!(field.text(), "one 2");
        assert!(session.in_step(&field.text_input().unwrap()));
    }

    #[test]
    fn follows_the_focus() {
        let (name, age) = (TextBox::new(), NumberBox::new());
        let (window, page) = (Window::new("test"), Stack::vertical());
        page.add(&name);
        page.add(&age);
        window.add(&page);
        let mut typing = Typing::default();
        assert_eq!(typing.follow(&window, false), Follow::Nothing);
        assert!(!typing.active());

        name.focus();
        let edit = |follow| match follow {
            Follow::Edit(edit) => edit,
            other => panic!("{other:?}"),
        };
        let first = edit(typing.follow(&window, false));
        assert!(first.open && first.kind == TextKind::Line);
        assert_eq!(typing.follow(&window, false), Follow::Nothing, "in step");

        // Typed with the keyboard: it already has that.
        name.key(&typing.report(first.number, "hey".into(), 3, 3).unwrap());
        assert_eq!((name.text().as_str(), typing.follow(&window, false)), ("hey", Follow::Nothing));
        // Changed by the app: a new copy, but a closed keyboard stays closed.
        name.set_text("hello");
        let changed = edit(typing.follow(&window, false));
        assert!(!changed.open && changed.text == "hello" && changed.number != first.number);
        assert!(edit(typing.follow(&window, true)).open, "tapped");

        age.focus();
        let other = edit(typing.follow(&window, false));
        assert!(other.open && other.kind == TextKind::Number);
        window.drop_focus_for_press();
        window.settle_focus();
        assert_eq!(typing.follow(&window, false), Follow::Close);
        assert!(!typing.active());
    }
}
