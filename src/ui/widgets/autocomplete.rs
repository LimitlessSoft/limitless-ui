use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::{Rc, Weak};

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::finger;
use crate::ui::icons::Icon;
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Cursor, Input, Key, TextInput, Widget, WidgetBase};
use crate::ui::widgets::editor::Editor;
use crate::ui::widgets::Axis;

/// Horizontal padding of a suggestion's text.
const PAD_X: f32 = 12.0;
/// Space around the rows inside the open list, and between it and the box.
const LIST_PAD: f32 = 4.0;
/// Each row's vertical padding in the open list.
const ITEM_PAD_Y: f32 = 6.0;

type ChangeFn = Box<dyn FnMut(&AutoComplete)>;
type PickFn = Box<dyn FnMut(&AutoComplete, &str)>;
type SourceFn = Box<dyn FnMut(&str) -> Vec<String>>;

/// How typed text picks suggestions in an `AutoComplete`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatchMode {
    /// Suggestions starting with the text.
    Prefix,
    /// Suggestions containing the text; those starting with it first.
    #[default]
    Contains,
    /// Suggestions containing the text's characters in order, not
    /// necessarily together ("bnn" finds "Banana"); best matches first,
    /// favoring runs of characters and word starts.
    Fuzzy,
}

/// A one-line text input that suggests completions as you type.
///
/// ```ignore
/// let fruit = AutoComplete::new(["Apple", "Apricot", "Banana", "Cherry"])
///     .placeholder("Fruit");
/// fruit.on_pick(|_, picked| println!("picked {picked}"));
/// fruit.on_change(|fruit| println!("typed {}", fruit.text()));
///
/// // Fuzzy matching, at most 5 rows, the rest of the best match shown
/// // grey after the text (Right arrow takes it):
/// let cmd = AutoComplete::new(commands)
///     .match_mode(MatchMode::Fuzzy)
///     .max_results(5)
///     .inline_completion(true);
///
/// // Suggestions computed from the text, e.g. from a database:
/// let city = AutoComplete::default().source(|text| lookup_cities(text));
/// ```
///
/// Suggestions matching the typed text (see `MatchMode`; case is ignored
/// unless `case_sensitive`) show in a list under the box, with the matched
/// characters in the accent color. Up/Down move through them, Enter or Tab
/// puts the highlighted one in the box, Escape closes the list. Down opens
/// it again. Enter with the list closed calls `on_submit`.
///
/// Cloning gives another handle to the same box, not a copy.
#[derive(Clone)]
pub struct AutoComplete(Rc<Inner>);

struct Inner {
    editor: Editor,
    suggestions: RefCell<Vec<String>>,
    /// Suggestions matching the current text, best first: (index into
    /// `suggestions`, byte ranges of the matched characters in it).
    matches: RefCell<Vec<(usize, Vec<Range<usize>>)>>,
    mode: Cell<MatchMode>,
    case_sensitive: Cell<bool>,
    /// Color the matched characters in the list.
    highlight: Cell<bool>,
    /// Most matches listed.
    max_results: Cell<Option<usize>>,
    /// Shown as the only row when nothing matches; `None`: no list then.
    empty_text: RefCell<Option<String>>,
    /// Show the rest of the highlighted match after the text.
    inline: Cell<bool>,
    /// Computes the suggestions from the text, instead of a fixed list.
    source: RefCell<Option<SourceFn>>,
    /// Characters to type before suggestions show.
    min_chars: Cell<usize>,
    /// Rows the open list shows before it scrolls.
    max_visible: Cell<usize>,
    on_change: RefCell<Option<ChangeFn>>,
    on_pick: RefCell<Option<PickFn>>,
    on_submit: RefCell<Option<ChangeFn>>,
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
            mode: Cell::new(MatchMode::Contains),
            case_sensitive: Cell::new(false),
            highlight: Cell::new(true),
            max_results: Cell::new(None),
            empty_text: RefCell::new(None),
            inline: Cell::new(false),
            source: RefCell::new(None),
            min_chars: Cell::new(1),
            max_visible: Cell::new(8),
            on_change: RefCell::new(None),
            on_pick: RefCell::new(None),
            on_submit: RefCell::new(None),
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

    /// An icon left of the text, e.g. `Icon::Search`.
    pub fn icon(self, icon: Icon) -> Self {
        self.0.editor.set_icon(Some(icon));
        self
    }

    /// How many characters to type before suggestions show (default 1;
    /// 0 shows them all when the box is clicked or Down is pressed while
    /// it is empty).
    pub fn min_chars(self, n: usize) -> Self {
        self.0.min_chars.set(n);
        self
    }

    /// How many rows the list shows before it scrolls (default 8).
    pub fn max_visible(self, rows: usize) -> Self {
        self.0.max_visible.set(rows.max(1));
        self
    }

    /// How the text picks suggestions (default `MatchMode::Contains`).
    pub fn match_mode(self, mode: MatchMode) -> Self {
        self.0.mode.set(mode);
        self.refilter();
        self
    }

    /// Tell upper and lower case apart when matching (default false).
    pub fn case_sensitive(self, on: bool) -> Self {
        self.0.case_sensitive.set(on);
        self.refilter();
        self
    }

    /// Color the matched characters of each suggestion (default true).
    pub fn highlight_matches(self, on: bool) -> Self {
        self.0.highlight.set(on);
        self
    }

    /// List at most `n` matches, the best ones (default: all).
    pub fn max_results(self, n: usize) -> Self {
        self.0.max_results.set(Some(n.max(1)));
        self.refilter();
        self
    }

    /// When nothing matches, still open the list with this grey line
    /// (e.g. "No results") instead of closing it.
    pub fn empty_text(self, text: impl Into<String>) -> Self {
        *self.0.empty_text.borrow_mut() = Some(text.into());
        self
    }

    /// Show the rest of the highlighted suggestion in grey after the text
    /// when it starts with what was typed; Right arrow (or Tab) takes it
    /// (default false).
    pub fn inline_completion(self, on: bool) -> Self {
        self.0.inline.set(on);
        self
    }

    /// Get the suggestions from `source`, called with the text after every
    /// edit, instead of a fixed list. It decides what matches; the list
    /// shows what it returns in that order (`max_results` still applies),
    /// with the characters matching the text colored.
    pub fn source(self, source: impl FnMut(&str) -> Vec<String> + 'static) -> Self {
        *self.0.source.borrow_mut() = Some(Box::new(source));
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

    /// The fixed suggestions, or with a `source` what it last returned.
    pub fn suggestions(&self) -> Vec<String> {
        self.0.suggestions.borrow().clone()
    }

    /// Replace the suggestions. An open list updates to match.
    pub fn set_suggestions<S: Into<String>>(&self, suggestions: impl IntoIterator<Item = S>) {
        *self.0.suggestions.borrow_mut() = suggestions.into_iter().map(Into::into).collect();
        self.refilter();
        if !self.has_list() {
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

    /// What to do when Enter is pressed with the list closed (e.g. search
    /// for the typed text).
    pub fn on_submit(&self, f: impl FnMut(&AutoComplete) + 'static) {
        *self.0.on_submit.borrow_mut() = Some(Box::new(f));
    }

    /// Whether the suggestion list is showing.
    pub fn is_open(&self) -> bool {
        self.find_window().is_some_and(|w| w.is_popup(self.0.list.base()))
    }

    /// Whether there is anything to list: matches, or the `empty_text`
    /// once enough has been typed.
    fn has_list(&self) -> bool {
        if !self.0.matches.borrow().is_empty() {
            return true;
        }
        let typed = self.0.editor.text().chars().count();
        self.0.empty_text.borrow().is_some() && typed > 0 && typed >= self.0.min_chars.get()
    }

    /// Show the suggestion list, if there is anything to show.
    pub fn open(&self) {
        if !self.has_list() {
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
            let case = self.0.case_sensitive.get();
            let mode = self.0.mode.get();
            let fresh = self.0.source.borrow_mut().as_mut().map(|source| source(&text));
            if let Some(fresh) = fresh {
                // The source decided what matches: keep it all, in order.
                *self.0.suggestions.borrow_mut() = fresh;
                let all = self.0.suggestions.borrow();
                found.extend(all.iter().enumerate().map(|(i, s)| {
                    let ranges = match_text(s, &text, mode, case).map_or(Vec::new(), |(_, r)| r);
                    (i, ranges)
                }));
            } else {
                let all = self.0.suggestions.borrow();
                let mut scored: Vec<(i32, usize, Vec<Range<usize>>)> = all
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| match_text(s, &text, mode, case).map(|(score, r)| (score, i, r)))
                    .collect();
                // Best first; stable, so otherwise in the given order.
                scored.sort_by_key(|(score, _, _)| -score);
                found.extend(scored.into_iter().map(|(_, i, r)| (i, r)));
                // Nothing left to complete: the text already is the only match.
                if found.len() == 1 && all[found[0].0] == text {
                    found.clear();
                }
            }
            if let Some(max) = self.0.max_results.get() {
                found.truncate(max);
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
        if self.has_list() {
            self.open();
        } else {
            self.close();
        }
        fire(&self.0.on_change, self);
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

    /// The rest of the highlighted match after the typed text, if it
    /// starts with it (`inline_completion`, list open, caret at the end).
    fn completion(&self) -> Option<String> {
        if !self.0.inline.get() || !self.is_open() {
            return None;
        }
        let text = self.0.editor.text();
        let at_end = self.0.editor.selection() == (text.len()..text.len());
        if text.is_empty() || !at_end {
            return None;
        }
        let matches = self.0.matches.borrow();
        let (i, _) = matches.get(self.0.list.0.highlighted.get())?;
        let all = self.0.suggestions.borrow();
        let s = &all[*i];
        let (_, ranges) = match_text(s, &text, MatchMode::Prefix, self.0.case_sensitive.get())?;
        let end = ranges.last().map_or(0, |r| r.end);
        (end < s.len()).then(|| s[end..].to_string())
    }
}

/// Run the callback in `slot`, taken out while it runs so it may replace itself.
fn fire(slot: &RefCell<Option<ChangeFn>>, ac: &AutoComplete) {
    let Some(mut f) = slot.borrow_mut().take() else {
        return;
    };
    f(ac);
    let mut slot = slot.borrow_mut();
    if slot.is_none() {
        *slot = Some(f);
    }
}

/// How well `hay` matches `needle` in `mode` (higher is better) and the
/// byte ranges of `hay` that matched, or `None` if it doesn't match.
fn match_text(hay: &str, needle: &str, mode: MatchMode, case: bool) -> Option<(i32, Vec<Range<usize>>)> {
    match mode {
        MatchMode::Prefix => {
            let r = find(hay, needle, case).filter(|r| r.start == 0)?;
            Some((0, vec![r]))
        }
        MatchMode::Contains => {
            let r = find(hay, needle, case)?;
            // Matches at the start first.
            Some((if r.start == 0 { 1 } else { 0 }, vec![r]))
        }
        MatchMode::Fuzzy => fuzzy(hay, needle, case),
    }
}

fn same(a: char, b: char, case: bool) -> bool {
    if case {
        a == b
    } else {
        a.to_lowercase().eq(b.to_lowercase())
    }
}

/// Byte range of the first place `needle` occurs in `hay` (ignoring case
/// unless `case`).
fn find(hay: &str, needle: &str, case: bool) -> Option<Range<usize>> {
    if needle.is_empty() {
        return Some(0..0);
    }
    hay.char_indices().find_map(|(start, _)| {
        let mut rest = hay[start..].char_indices();
        let mut end = start;
        for n in needle.chars() {
            let (i, h) = rest.next()?;
            if !same(h, n, case) {
                return None;
            }
            end = start + i + h.len_utf8();
        }
        Some(start..end)
    })
}

/// Byte range of the first place `needle` occurs in `hay`, ignoring case.
#[cfg(test)]
fn find_ignore_case(hay: &str, needle: &str) -> Option<Range<usize>> {
    find(hay, needle, false)
}

/// `needle`'s characters found in order in `hay` (each as early as
/// possible). Runs of neighbors and characters at word starts score more;
/// a late first match scores less.
fn fuzzy(hay: &str, needle: &str, case: bool) -> Option<(i32, Vec<Range<usize>>)> {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut score = 0i32;
    let mut chars = hay.char_indices();
    let mut prev: Option<char> = None;
    for n in needle.chars() {
        loop {
            let (i, h) = chars.next()?;
            let before = prev.replace(h);
            if !same(h, n, case) {
                continue;
            }
            let word_start = match before {
                None => true,
                Some(p) => !p.is_alphanumeric() || (p.is_lowercase() && h.is_uppercase()),
            };
            let run = ranges.last().is_some_and(|r| r.end == i);
            score += 1 + if run { 5 } else { 0 } + if word_start { 3 } else { 0 };
            match ranges.last_mut() {
                Some(r) if run => r.end = i + h.len_utf8(),
                _ => ranges.push(i..i + h.len_utf8()),
            }
            break;
        }
    }
    let first = ranges.first().map_or(0, |r| hay[..r.start].chars().count()) as i32;
    Some((score - first.min(10), ranges))
}

impl Widget for AutoComplete {
    fn base(&self) -> &WidgetBase {
        &self.0.editor.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let node = self.0.editor.access_node(AccessRole::EditableComboBox);
        Some(node.expanded(self.is_open()))
    }

    fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
        match action {
            AccessAction::Click => self.focus(),
            AccessAction::Expand => {
                self.focus();
                self.refilter();
                self.open();
            }
            AccessAction::Collapse => self.close(),
            _ => return self.0.editor.access_action(action),
        }
        true
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        self.0.editor.layout(text, origin, constraints)
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        self.0.editor.paint(canvas, self.has_focus() || self.is_open());
        if let Some(rest) = self.completion() {
            let t = theme::current();
            let view = self.0.editor.text_view();
            let at = self.0.editor.text_end();
            canvas.with_clip(view, |canvas| canvas.draw_text(&rest, at, t.font_size, t.text_dim));
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if rect.contains(press) && rect.contains(release) {
            let this = self.clone();
            out.push(Box::new(move || {
                this.focus();
                this.0.editor.place_caret(release);
                if this.0.min_chars.get() == 0 && !this.is_open() {
                    this.refilter();
                    this.open();
                }
            }));
        }
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        self.rect().contains(at).then_some(Cursor::Text)
    }

    fn key(&self, key: &Key) -> bool {
        let open = self.is_open();
        let page = self.0.max_visible.get() as isize;
        let any = !self.0.matches.borrow().is_empty();
        match key {
            Key::Down if open => self.step(1),
            Key::Up if open => self.step(-1),
            Key::PageDown if open => self.step(page),
            Key::PageUp if open => self.step(-page),
            Key::Enter | Key::Tab if open && any => self.pick(self.0.list.0.highlighted.get()),
            Key::Right if self.completion().is_some() => self.pick(self.0.list.0.highlighted.get()),
            Key::Enter if !open && self.0.on_submit.borrow().is_some() => fire(&self.0.on_submit, self),
            Key::Down => {
                self.refilter();
                self.open();
            }
            _ => return self.0.editor.key(key),
        }
        true
    }

    fn text_input(&self) -> Option<TextInput> {
        self.0.editor.text_input()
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

    fn access_node(&self) -> Option<AccessNode> {
        let owner = self.owner()?;
        let (matches, all) = (owner.0.matches.borrow(), owner.0.suggestions.borrow());
        let (view, item_h, scroll) = (self.view(), self.0.item_height.get(), self.0.scroll.get());
        let mut node =
            AccessNode::new(AccessRole::List).name("Suggestions").scroll_y(scroll, self.max_scroll(matches.len()));
        for (row, (i, _)) in matches.iter().enumerate() {
            let y = view.y + row as f32 * item_h - scroll;
            if y + item_h <= view.y || y >= view.y + view.h {
                continue;
            }
            let on = row == self.0.highlighted.get();
            let item = AccessNode::new(AccessRole::ListItem)
                .name(&all[*i])
                .rect(Rect::new(Point::new(view.x, y), Size::new(view.w, item_h)))
                .position(row, matches.len())
                .selected(on)
                .active(on)
                .clickable();
            node.push_part(*i as u64, item);
        }
        if matches.is_empty() {
            node.description = owner.0.empty_text.borrow().clone();
        }
        Some(node)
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

        // With nothing matching, one row for the `empty_text`.
        let rows = len.min(owner.0.max_visible.get()).max(1);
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
        canvas.draw_shadow(rect, t.radius, t.popup_shadow);
        canvas.fill_rounded_rect(rect, t.radius, t.border);
        canvas.fill_rounded_rect(rect.inset(1.0), t.radius - 1.0, t.surface);

        let view = self.view();
        let item_h = self.0.item_height.get();
        let scroll = self.0.scroll.get();
        let font = t.font_size;
        let text_h = canvas.text().line_height(font);
        let all = owner.0.suggestions.borrow();
        let matches = owner.0.matches.borrow();
        let highlight = owner.0.highlight.get();
        canvas.with_clip(view, |canvas| {
            if matches.is_empty() {
                if let Some(empty) = &*owner.0.empty_text.borrow() {
                    let at = Point::new(view.x + PAD_X - LIST_PAD, view.y + (item_h - text_h) / 2.0);
                    canvas.draw_text(empty, at, font, t.text_dim);
                }
                return;
            }
            for (row, (i, ranges)) in matches.iter().enumerate() {
                let y = view.y + row as f32 * item_h - scroll;
                if y + item_h < view.y || y > view.y + view.h {
                    continue;
                }
                let bounds = Rect::new(Point::new(view.x, y), Size::new(view.w, item_h));
                if row == self.0.highlighted.get() {
                    canvas.fill_rounded_rect(bounds, (t.radius - LIST_PAD).max(2.0), t.hover);
                }
                // The suggestion in pieces, the matched ones in the accent color.
                let s = &all[*i];
                let mut x = view.x + PAD_X - LIST_PAD;
                let ty = y + (item_h - text_h) / 2.0;
                let mut pieces = Vec::new();
                let mut pos = 0;
                for r in ranges.iter().filter(|_| highlight) {
                    pieces.push((&s[pos..r.start], t.text));
                    pieces.push((&s[r.clone()], t.accent));
                    pos = r.end;
                }
                pieces.push((&s[pos..], t.text));
                for (part, color) in pieces {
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
        if !self.rect().contains(at) || finger::axis() == Some(Axis::Horizontal) {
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

    use super::{find_ignore_case, fuzzy, MatchMode};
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
    fn fuzzy_matches_in_order_and_ranks_runs() {
        let (_, ranges) = fuzzy("Banana", "bnn", false).unwrap();
        assert_eq!(ranges, [0..1, 2..3, 4..5]);
        assert!(fuzzy("Banana", "nb", false).is_none());
        let (_, ranges) = fuzzy("get_value", "gva", false).unwrap();
        assert_eq!(ranges, [0..1, 4..6]);
        let ac = AutoComplete::new(["Open Recent", "Save As", "Select All"]).match_mode(MatchMode::Fuzzy);
        ac.set_text("sa");
        assert_eq!(ac.matches()[0], "Save As", "a run beats scattered letters");
        assert!(ac.matches().contains(&"Select All".to_string()));
    }

    #[test]
    fn prefix_mode_case_and_max_results() {
        let ac = AutoComplete::new(["apple", "Apricot", "grape"]).match_mode(MatchMode::Prefix);
        ac.set_text("ap");
        assert_eq!(ac.matches(), ["apple", "Apricot"]);
        let ac = AutoComplete::new(["apple", "Apricot", "grape"]).case_sensitive(true);
        ac.set_text("Ap");
        assert_eq!(ac.matches(), ["Apricot"]);
        let ac = AutoComplete::new(["a1", "a2", "a3"]).max_results(2);
        ac.set_text("a");
        assert_eq!(ac.matches().len(), 2);
    }

    #[test]
    fn source_supplies_suggestions() {
        let ac = AutoComplete::default().source(|text| (1..=3).map(|n| format!("{text}{n}")).collect());
        ac.set_text("x");
        assert_eq!(ac.matches(), ["x1", "x2", "x3"]);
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

    #[test]
    fn inline_completion_and_submit() {
        let window = Window::new("test");
        let ac = AutoComplete::new(["Strawberry"]).inline_completion(true).empty_text("No results");
        window.add(&ac);
        let submitted = Rc::new(RefCell::new(String::new()));
        let seen = submitted.clone();
        ac.on_submit(move |ac| *seen.borrow_mut() = ac.text());
        type_text(&ac, "str");
        assert_eq!(ac.completion().as_deref(), Some("awberry"));
        ac.key(&Key::Right);
        assert_eq!(ac.text(), "Strawberry");
        type_text(&ac, "!");
        assert!(ac.is_open(), "the empty text keeps the list open");
        ac.close();
        ac.key(&Key::Enter);
        assert_eq!(*submitted.borrow(), "Strawberry!");
    }
}
