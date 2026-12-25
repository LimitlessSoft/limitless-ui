//! `Table` value formatting: number, currency, percent, date and size
//! formats per column, conditional formatting (styles by condition, color
//! scales and data bars), aggregates (sum, average, ...) in the footer and
//! group rows, and find with highlighting.
//!
//! Formats only change how values look: sorting, filtering, copying and
//! (unless `export_formatted` is on) exporting use the cell text as it is.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect};
use crate::render::canvas::Canvas;
use crate::ui::theme;
use crate::ui::widgets::rows::{rect, PAD_X};
use crate::ui::widgets::table_cells::CellStyle;
use crate::ui::widgets::table_columns::Span;
use crate::ui::widgets::table_data::{parse_date, parse_number};
use crate::ui::widgets::table_rows::draw_cell_text;
use crate::ui::widgets::Table;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// How a `Table` column's values are shown (see `Table::column_format`).
/// Text that does not fit the format (not a number, not a date) is shown
/// as it is.
///
/// ```ignore
/// table.set_column_format(2, CellFormat::currency("$", 2)); // 1234.5 -> $1,234.50
/// table.set_column_format(3, CellFormat::date("D MMM YYYY")); // 2024-03-09 -> 9 Mar 2024
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub enum CellFormat {
    /// The text as it is (the default).
    #[default]
    Plain,
    /// A number with `decimals` places, and `,` between thousands if
    /// `thousands`.
    Number { decimals: usize, thousands: bool },
    /// Money: `symbol` before the number, `decimals` places, thousands
    /// separated. Negative amounts start with "-".
    Currency { symbol: String, decimals: usize },
    /// A fraction shown as a percentage: 0.25 -> "25%".
    Percent { decimals: usize },
    /// A `YYYY-MM-DD` date written with a pattern: `YYYY`, `YY`, `MMMM`
    /// (January), `MMM` (Jan), `MM` (01), `M` (1), `DD` (09) and `D` (9);
    /// anything else is copied.
    Date(String),
    /// A count of bytes: 1536 -> "1.5 KB".
    Bytes,
    /// Text put before and after non-blank values: ("", " kg").
    Affix { prefix: String, suffix: String },
}

impl CellFormat {
    /// A number with `decimals` places and thousands separators.
    pub fn number(decimals: usize) -> Self {
        CellFormat::Number { decimals, thousands: true }
    }

    /// Money with `symbol` in front and `decimals` places.
    pub fn currency(symbol: impl Into<String>, decimals: usize) -> Self {
        CellFormat::Currency { symbol: symbol.into(), decimals }
    }

    /// A fraction as a percentage with `decimals` places.
    pub fn percent(decimals: usize) -> Self {
        CellFormat::Percent { decimals }
    }

    /// A date written with `pattern` (see `CellFormat::Date`).
    pub fn date(pattern: impl Into<String>) -> Self {
        CellFormat::Date(pattern.into())
    }

    /// Text before and after each non-blank value.
    pub fn affix(prefix: impl Into<String>, suffix: impl Into<String>) -> Self {
        CellFormat::Affix { prefix: prefix.into(), suffix: suffix.into() }
    }

    /// `text` in this format.
    pub fn apply(&self, text: &str) -> String {
        let num = || parse_number(text);
        let or_text = |s: Option<String>| s.unwrap_or_else(|| text.to_string());
        match self {
            CellFormat::Plain => text.to_string(),
            CellFormat::Number { decimals, thousands } => {
                or_text(num().map(|v| group_digits(v, *decimals, if *thousands { "," } else { "" })))
            }
            CellFormat::Currency { symbol, decimals } => or_text(num().map(|v| {
                let s = group_digits(v.abs(), *decimals, ",");
                let minus = if v < 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0') { "-" } else { "" };
                format!("{minus}{symbol}{s}")
            })),
            CellFormat::Percent { decimals } => {
                or_text(num().map(|v| format!("{}%", group_digits(v * 100.0, *decimals, ","))))
            }
            CellFormat::Date(pattern) => or_text(parse_date(text).map(|(y, m, d)| format_date(pattern, y, m, d))),
            CellFormat::Bytes => or_text(num().map(bytes)),
            CellFormat::Affix { prefix, suffix } => {
                if text.trim().is_empty() {
                    text.to_string()
                } else {
                    format!("{prefix}{text}{suffix}")
                }
            }
        }
    }
}

/// `v` with `decimals` places and `sep` between groups of three digits.
fn group_digits(v: f64, decimals: usize, sep: &str) -> String {
    let s = format!("{v:.decimals$}");
    let (sign, s) = s.strip_prefix('-').map_or(("", s.as_str()), |r| ("-", r));
    let (int, frac) = s.split_once('.').map_or((s, None), |(i, f)| (i, Some(f)));
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push_str(sep);
        }
        out.push(c);
    }
    if let Some(frac) = frac {
        out.push('.');
        out.push_str(frac);
    }
    format!("{sign}{out}")
}

fn bytes(v: f64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = v;
    let mut unit = 0;
    while v.abs() >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} B", v.round() as i64)
    } else {
        let s = format!("{v:.1}");
        format!("{} {}", s.trim_end_matches(".0"), UNITS[unit])
    }
}

fn format_date(pattern: &str, y: i32, m: u32, d: u32) -> String {
    let month = MONTHS[(m as usize - 1).min(11)];
    let mut out = String::new();
    let mut rest = pattern;
    while !rest.is_empty() {
        let tokens: [(&str, String); 8] = [
            ("YYYY", format!("{y:04}")),
            ("YY", format!("{:02}", y.rem_euclid(100))),
            ("MMMM", month.to_string()),
            ("MMM", month[..3].to_string()),
            ("MM", format!("{m:02}")),
            ("M", m.to_string()),
            ("DD", format!("{d:02}")),
            ("D", d.to_string()),
        ];
        match tokens.iter().find(|(t, _)| rest.starts_with(t)) {
            Some((t, v)) => {
                out.push_str(v);
                rest = &rest[t.len()..];
            }
            None => {
                let c = rest.chars().next().unwrap_or_default();
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    out
}

/// A test on one cell's text, for conditional formatting (`FormatRule`)
/// and value filters (`Table::set_value_filter`).
#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    /// A number greater than this.
    Above(f64),
    /// A number less than this.
    Below(f64),
    /// A number from one value to the other, both included.
    Between(f64, f64),
    /// The same text, ignoring case and spaces around it.
    Equals(String),
    /// Text containing this, ignoring case.
    Contains(String),
    /// Empty or only spaces.
    Blank,
    /// Anything but blank.
    NotBlank,
    /// Exactly one of these texts.
    OneOf(Vec<String>),
}

impl Condition {
    /// Whether `text` passes.
    pub fn matches(&self, text: &str) -> bool {
        let num = || parse_number(text);
        match self {
            Condition::Above(x) => num().is_some_and(|v| v > *x),
            Condition::Below(x) => num().is_some_and(|v| v < *x),
            Condition::Between(a, b) => num().is_some_and(|v| v >= a.min(*b) && v <= a.max(*b)),
            Condition::Equals(s) => text.trim().to_lowercase() == s.trim().to_lowercase(),
            Condition::Contains(s) => text.to_lowercase().contains(&s.to_lowercase()),
            Condition::Blank => text.trim().is_empty(),
            Condition::NotBlank => !text.trim().is_empty(),
            Condition::OneOf(values) => values.iter().any(|v| v == text),
        }
    }
}

/// A conditional format for a `Table` column (see `Table::format_rule`).
/// Rules apply in the order added; a `cell_style` function still has the
/// last word.
///
/// ```ignore
/// let red = CellStyle::new().color(Color::rgb(0xe05252)).bold(true);
/// let table = table
///     .format_rule(2, FormatRule::when(Condition::Below(0.0), red))
///     .format_rule(3, FormatRule::data_bar(Color::rgba(0x3b82f6, 90)))
///     .format_rule(4, FormatRule::color_scale(Color::rgb(0x2a3b55), Color::rgb(0x2f8f5b)));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub enum FormatRule {
    /// Cells passing the condition get the style.
    When(Condition, CellStyle),
    /// Fill each number's cell with a color between the first (the
    /// column's smallest number) and the second (its largest).
    ColorScale(Color, Color),
    /// Draw a bar behind each number, as long as the number is big
    /// compared with the column's largest (with negatives: across the
    /// column's range).
    DataBar(Color),
}

impl FormatRule {
    /// Style cells that pass `condition`.
    pub fn when(condition: Condition, style: CellStyle) -> Self {
        FormatRule::When(condition, style)
    }

    /// Shade numbers from `low` to `high` (see `FormatRule::ColorScale`).
    pub fn color_scale(low: Color, high: Color) -> Self {
        FormatRule::ColorScale(low, high)
    }

    /// Bars behind numbers (see `FormatRule::DataBar`).
    pub fn data_bar(color: Color) -> Self {
        FormatRule::DataBar(color)
    }
}

/// A summary of a column's values, for the footer and group rows (see
/// `Table::column_aggregate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aggregate {
    /// The total of the values that are numbers.
    Sum,
    /// The mean of the values that are numbers.
    Average,
    /// The smallest number.
    Min,
    /// The largest number.
    Max,
    /// How many values are not blank.
    Count,
    /// How many different values (not blank) there are.
    Distinct,
}

impl Aggregate {
    /// A short name: "Sum", "Avg", "Min", "Max", "Count", "Distinct".
    pub fn name(self) -> &'static str {
        match self {
            Aggregate::Sum => "Sum",
            Aggregate::Average => "Avg",
            Aggregate::Min => "Min",
            Aggregate::Max => "Max",
            Aggregate::Count => "Count",
            Aggregate::Distinct => "Distinct",
        }
    }

    /// The summary of `values`, or `None` if there is nothing to sum up
    /// (no numbers, for the number aggregates).
    pub fn compute(self, values: &[&str]) -> Option<f64> {
        let numbers = || values.iter().filter_map(|v| parse_number(v));
        match self {
            Aggregate::Sum => numbers().reduce(|a, b| a + b),
            Aggregate::Average => {
                let (sum, n) = numbers().fold((0.0, 0usize), |(s, n), v| (s + v, n + 1));
                (n > 0).then_some(sum / n as f64)
            }
            Aggregate::Min => numbers().reduce(f64::min),
            Aggregate::Max => numbers().reduce(f64::max),
            Aggregate::Count => Some(values.iter().filter(|v| !v.trim().is_empty()).count() as f64),
            Aggregate::Distinct => {
                let set: HashSet<&str> = values.iter().map(|v| v.trim()).filter(|v| !v.is_empty()).collect();
                Some(set.len() as f64)
            }
        }
    }

    /// Whether the result is a count (shown as a whole number, never in
    /// the column's format).
    fn is_count(self) -> bool {
        matches!(self, Aggregate::Count | Aggregate::Distinct)
    }
}

/// A number written plainly, with at most `places` decimals.
fn plain_number(v: f64, places: usize) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let s = format!("{v:.places$}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// How the rules make one cell look.
#[derive(Default)]
pub(super) struct RuleLook {
    pub style: CellStyle,
    /// A data bar: the part of the cell it fills (0 to 1), from where
    /// (0 to 1), and its color.
    pub bar: Option<(f32, f32, Color)>,
}

/// The format state a `Table` keeps.
#[derive(Default)]
pub(super) struct FormatState {
    formats: RefCell<HashMap<usize, CellFormat>>,
    rules: RefCell<HashMap<usize, Vec<FormatRule>>>,
    aggregates: RefCell<HashMap<usize, Aggregate>>,
    /// Each ruled column's smallest and largest number, worked out once
    /// per paint for color scales and data bars.
    ranges: RefCell<HashMap<usize, Option<(f64, f64)>>>,
    /// Text to highlight, lower case.
    find: RefCell<String>,
    export_formatted: Cell<bool>,
}

impl Table {
    fn fs(&self) -> &FormatState {
        &self.0.fmt
    }

    // ---- formats ----

    /// Show column `col`'s values in `format` (see `CellFormat`).
    pub fn column_format(self, col: usize, format: CellFormat) -> Self {
        self.set_column_format(col, format);
        self
    }

    pub fn set_column_format(&self, col: usize, format: CellFormat) {
        let mut formats = self.fs().formats.borrow_mut();
        if format == CellFormat::Plain {
            formats.remove(&col);
        } else {
            formats.insert(col, format);
        }
    }

    /// Column `col`'s format.
    pub fn column_cell_format(&self, col: usize) -> CellFormat {
        self.fs().formats.borrow().get(&col).cloned().unwrap_or_default()
    }

    /// The text a cell shows: its value in the column's format.
    pub fn display_text(&self, row: usize, col: usize) -> Option<String> {
        Some(self.format_text(col, &self.cell(row, col)?))
    }

    /// Make `to_csv`, `to_tsv`, `to_markdown` and the selection exports
    /// write values as shown (formatted) instead of as stored (default false).
    pub fn export_formatted(self, formatted: bool) -> Self {
        self.fs().export_formatted.set(formatted);
        self
    }

    // ---- conditional formatting ----

    /// Add a conditional format to column `col` (see `FormatRule`).
    pub fn format_rule(self, col: usize, rule: FormatRule) -> Self {
        self.add_format_rule(col, rule);
        self
    }

    pub fn add_format_rule(&self, col: usize, rule: FormatRule) {
        self.fs().rules.borrow_mut().entry(col).or_default().push(rule);
    }

    /// Remove column `col`'s conditional formats.
    pub fn clear_format_rules(&self, col: usize) {
        self.fs().rules.borrow_mut().remove(&col);
    }

    /// Column `col`'s conditional formats, in the order they apply.
    pub fn format_rules(&self, col: usize) -> Vec<FormatRule> {
        self.fs().rules.borrow().get(&col).cloned().unwrap_or_default()
    }

    // ---- aggregates ----

    /// Sum up column `col` with `aggregate`: the result shows in the footer
    /// (after a `footer` function's own text, if it gives none for the
    /// column) as "Sum 1,234", and in group header rows under the column.
    pub fn column_aggregate(self, col: usize, aggregate: Aggregate) -> Self {
        self.set_column_aggregate(col, Some(aggregate));
        self
    }

    /// Set or remove (`None`) column `col`'s aggregate.
    pub fn set_column_aggregate(&self, col: usize, aggregate: Option<Aggregate>) {
        let mut aggs = self.fs().aggregates.borrow_mut();
        match aggregate {
            Some(a) => aggs.insert(col, a),
            None => aggs.remove(&col),
        };
    }

    /// Column `col`'s aggregate over the rows shown (all pages), in the
    /// column's format, e.g. "$1,234.00" or "12" for a count.
    pub fn aggregate(&self, col: usize, aggregate: Aggregate) -> Option<String> {
        let rows = self.filtered_rows();
        self.aggregate_rows(col, aggregate, &rows)
    }

    // ---- find ----

    /// Highlight `text` (ignoring case) wherever it shows in a cell,
    /// without hiding any rows. Empty text stops highlighting. Use
    /// `find_next` and `find_previous` to step through the matches.
    pub fn set_find(&self, text: impl Into<String>) {
        *self.fs().find.borrow_mut() = text.into().to_lowercase();
    }

    /// The text being highlighted (lower case).
    pub fn find_text(&self) -> String {
        self.fs().find.borrow().clone()
    }

    /// Every cell showing the find text, as (data row, column), row by row
    /// in display order and across the shown columns.
    pub fn find_matches(&self) -> Vec<(usize, usize)> {
        let needle = self.find_text();
        if needle.is_empty() {
            return Vec::new();
        }
        let cols = self.shown_order();
        let mut found = Vec::new();
        for row in self.display_order() {
            for &c in &cols {
                if self.display_text(row, c).is_some_and(|s| s.to_lowercase().contains(&needle)) {
                    found.push((row, c));
                }
            }
        }
        found
    }

    /// Move to the next cell showing the find text after the current cell
    /// (wrapping around), select it and scroll it into view. Returns it.
    pub fn find_next(&self) -> Option<(usize, usize)> {
        self.find_step(true)
    }

    /// Like `find_next`, going backwards.
    pub fn find_previous(&self) -> Option<(usize, usize)> {
        self.find_step(false)
    }

    fn find_step(&self, forward: bool) -> Option<(usize, usize)> {
        let matches = self.find_matches();
        if matches.is_empty() {
            return None;
        }
        // Where the current cell is in reading order.
        let rows = self.display_order();
        let cols = self.shown_order();
        let key = |(r, c): (usize, usize)| {
            (rows.iter().position(|&x| x == r).unwrap_or(0), cols.iter().position(|&x| x == c).unwrap_or(0))
        };
        let next = match self.current_cell() {
            None => {
                if forward {
                    matches[0]
                } else {
                    matches[matches.len() - 1]
                }
            }
            Some(cur) => {
                let here = key(cur);
                let found = if forward {
                    matches.iter().find(|&&m| key(m) > here)
                } else {
                    matches.iter().rev().find(|&&m| key(m) < here)
                };
                *found.unwrap_or(if forward { &matches[0] } else { &matches[matches.len() - 1] })
            }
        };
        self.set_current_cell(next.0, next.1);
        Some(next)
    }

    // ---- hooks for the other table modules ----

    /// `text` in column `col`'s format.
    pub(super) fn format_text(&self, col: usize, text: &str) -> String {
        match self.fs().formats.borrow().get(&col) {
            Some(f) => f.apply(text),
            None => text.to_string(),
        }
    }

    /// Text for an export: formatted if `export_formatted` is on.
    pub(super) fn export_text(&self, row: usize, col: usize) -> String {
        let raw = self.cell(row, col).unwrap_or_default();
        if self.fs().export_formatted.get() {
            self.format_text(col, &raw)
        } else {
            raw
        }
    }

    /// Paint hook: forget last paint's column ranges.
    pub(super) fn begin_format_paint(&self) {
        self.fs().ranges.borrow_mut().clear();
    }

    /// What the find text is, for painting.
    pub(super) fn find_highlight(&self) -> String {
        self.find_text()
    }

    /// How column `col`'s rules make a cell with `text` look.
    pub(super) fn rule_look(&self, col: usize, text: &str) -> RuleLook {
        let mut look = RuleLook::default();
        let rules = self.fs().rules.borrow();
        let Some(rules) = rules.get(&col) else { return look };
        for rule in rules {
            match rule {
                FormatRule::When(cond, style) => {
                    if cond.matches(text) {
                        look.style = merge(look.style, *style);
                    }
                }
                FormatRule::ColorScale(low, high) => {
                    if let (Some(v), Some((lo, hi))) = (parse_number(text), self.column_range(col)) {
                        let k = if hi > lo { ((v - lo) / (hi - lo)) as f32 } else { 1.0 };
                        look.style.background = Some(blend(*low, *high, k.clamp(0.0, 1.0)));
                    }
                }
                FormatRule::DataBar(color) => {
                    if let (Some(v), Some((lo, hi))) = (parse_number(text), self.column_range(col)) {
                        let (lo, hi) = (lo.min(0.0), hi.max(0.0));
                        if hi > lo {
                            let zero = (-lo / (hi - lo)) as f32;
                            let at = ((v - lo) / (hi - lo)) as f32;
                            look.bar = Some(((at - zero).abs(), zero.min(at), *color));
                        }
                    }
                }
            }
        }
        look
    }

    /// Whether any column has an aggregate (the footer shows them).
    pub(super) fn has_aggregates(&self) -> bool {
        !self.fs().aggregates.borrow().is_empty()
    }

    /// The footer's aggregate text for column `col`: "Sum 1,234".
    pub(super) fn footer_aggregate(&self, col: usize) -> Option<String> {
        let agg = *self.fs().aggregates.borrow().get(&col)?;
        let value = self.aggregate(col, agg)?;
        Some(format!("{} {value}", agg.name()))
    }

    /// Paint hook: group `g`'s aggregates under their columns, in its
    /// header row `r`, where the group's label leaves room.
    pub(super) fn paint_group_aggregates(&self, canvas: &mut Canvas, g: usize, r: Rect, shown: &[Span], color: Color) {
        let aggs = self.fs().aggregates.borrow().clone();
        if aggs.is_empty() {
            return;
        }
        let t = theme::current();
        let ds = &self.0.data_state;
        let rows = ds.group_rows(g);
        let label_end = ds.group_label_end(canvas, g, self.0.rows.view()) + PAD_X;
        let line_h = canvas.text().line_height(t.font_size);
        let fg = if color == t.text { t.text_dim } else { color };
        for s in shown {
            let Some(&agg) = aggs.get(&s.col) else { continue };
            let Some(text) = self.aggregate_rows(s.col, agg, &rows) else { continue };
            let cell = rect(s.x + PAD_X, r.y, s.w - 2.0 * PAD_X, r.h);
            let w = canvas.text().measure(&text, t.font_size).w.min(cell.w);
            let x = s.text_x(cell, w);
            if x < label_end {
                continue;
            }
            let at = Point::new(x, r.y + (r.h - line_h) / 2.0);
            canvas.with_clip(s.clip(r.y, r.h), |canvas| {
                canvas.with_clip(cell, |canvas| {
                    draw_cell_text(canvas, &text, at, cell.w, fg);
                });
            });
        }
    }

    // ---- inside ----

    /// The data rows passing the filters, on every page and in closed
    /// groups too (not for a source: just the rows shown).
    fn filtered_rows(&self) -> Vec<usize> {
        let ds = &self.0.data_state;
        if ds.is_source() {
            return self.display_order();
        }
        let data = self.0.data.borrow();
        let matches = ds.matcher();
        let mut rows: Vec<usize> = (0..data.len()).filter(|&r| matches(&data[r])).collect();
        drop(matches);
        drop(data);
        self.sort_rows(&mut rows);
        rows
    }

    fn aggregate_rows(&self, col: usize, agg: Aggregate, rows: &[usize]) -> Option<String> {
        let cells: Vec<String> = rows.iter().map(|&r| self.cell(r, col).unwrap_or_default()).collect();
        let values: Vec<&str> = cells.iter().map(String::as_str).collect();
        let v = agg.compute(&values)?;
        if agg.is_count() {
            return Some(plain_number(v, 0));
        }
        let format = self.column_cell_format(col);
        Some(match format {
            CellFormat::Plain | CellFormat::Date(_) => plain_number(v, if agg == Aggregate::Average { 2 } else { 6 }),
            f => f.apply(&v.to_string()),
        })
    }

    /// Column `col`'s smallest and largest number among the rows passing
    /// the filters, kept until the next paint.
    fn column_range(&self, col: usize) -> Option<(f64, f64)> {
        if let Some(&r) = self.fs().ranges.borrow().get(&col) {
            return r;
        }
        let range = if self.0.data_state.is_source() {
            None
        } else {
            let data = self.0.data.borrow();
            let matches = self.0.data_state.matcher();
            data.iter()
                .filter(|r| matches(r))
                .filter_map(|r| r.get(col).and_then(|s| parse_number(s)))
                .fold(None, |acc: Option<(f64, f64)>, v| Some(acc.map_or((v, v), |(a, b)| (a.min(v), b.max(v)))))
        };
        self.fs().ranges.borrow_mut().insert(col, range);
        range
    }
}

/// `b`'s parts that are set, over `a`.
pub(super) fn merge(a: CellStyle, b: CellStyle) -> CellStyle {
    CellStyle { color: b.color.or(a.color), background: b.background.or(a.background), bold: a.bold || b.bold }
}

/// `a` moved `k` of the way to `b`, alpha too.
fn blend(a: Color, b: Color, k: f32) -> Color {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    Color { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: m(a.a, b.a) }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    #[test]
    fn formats() {
        assert_eq!(CellFormat::number(2).apply("1234567.891"), "1,234,567.89");
        assert_eq!(CellFormat::Number { decimals: 0, thousands: false }.apply("1234.6"), "1235");
        assert_eq!(CellFormat::currency("$", 2).apply("-1234.5"), "-$1,234.50");
        assert_eq!(CellFormat::currency("€", 0).apply("999"), "€999");
        assert_eq!(CellFormat::percent(1).apply("0.256"), "25.6%");
        assert_eq!(CellFormat::date("D MMM YYYY").apply("2024-03-09"), "9 Mar 2024");
        assert_eq!(CellFormat::date("DD.MM.YY").apply("2024-03-09 10:00"), "09.03.24");
        assert_eq!(CellFormat::date("MMMM D").apply("2024-12-01"), "December 1");
        assert_eq!(CellFormat::Bytes.apply("1536"), "1.5 KB");
        assert_eq!(CellFormat::Bytes.apply("512"), "512 B");
        assert_eq!(CellFormat::Bytes.apply("1048576"), "1 MB");
        assert_eq!(CellFormat::affix("", " kg").apply("12"), "12 kg");
        assert_eq!(CellFormat::affix("", " kg").apply(""), "");
        // Not a number or date: as it is.
        assert_eq!(CellFormat::number(2).apply("n/a"), "n/a");
        assert_eq!(CellFormat::date("D.M.").apply("soon"), "soon");
    }

    #[test]
    fn conditions() {
        assert!(Condition::Above(5.0).matches("6"));
        assert!(!Condition::Above(5.0).matches("x"));
        assert!(Condition::Below(0.0).matches("-1,000"));
        assert!(Condition::Between(10.0, 1.0).matches("10"));
        assert!(Condition::Equals("red".into()).matches(" Red "));
        assert!(Condition::Contains("ED".into()).matches("Red"));
        assert!(Condition::Blank.matches("  "));
        assert!(Condition::NotBlank.matches("a"));
        assert!(Condition::OneOf(vec!["a".into(), "b".into()]).matches("b"));
        assert!(!Condition::OneOf(vec!["a".into()]).matches("A"));
    }

    #[test]
    fn aggregates() {
        let v = ["1", "2", "x", "", "3", "3"];
        assert_eq!(Aggregate::Sum.compute(&v), Some(9.0));
        assert_eq!(Aggregate::Average.compute(&v), Some(2.25));
        assert_eq!(Aggregate::Min.compute(&v), Some(1.0));
        assert_eq!(Aggregate::Max.compute(&v), Some(3.0));
        assert_eq!(Aggregate::Count.compute(&v), Some(5.0));
        assert_eq!(Aggregate::Distinct.compute(&v), Some(4.0));
        assert_eq!(Aggregate::Sum.compute(&["a"]), None);

        let t = Table::new(["Name", "Price", "Team"])
            .rows([["a", "10", "x"], ["b", "2.5", "y"], ["c", "7", "x"]])
            .column_format(1, CellFormat::currency("$", 2))
            .column_aggregate(1, Aggregate::Sum)
            .column_aggregate(0, Aggregate::Count);
        assert_eq!(t.aggregate(1, Aggregate::Sum).as_deref(), Some("$19.50"));
        assert_eq!(t.footer_text(1).as_deref(), Some("Sum $19.50"));
        assert_eq!(t.footer_text(0).as_deref(), Some("Count 3"));
        assert_eq!(t.footer_text(2), None);
        assert_eq!(t.display_text(0, 1).as_deref(), Some("$10.00"));
        // Filtered rows only; the stored text does not change.
        t.set_search("x");
        assert_eq!(t.aggregate(1, Aggregate::Average).as_deref(), Some("$8.50"));
        assert_eq!(t.cell(0, 1).as_deref(), Some("10"));
    }

    #[test]
    fn rules_build_a_look() {
        let red = CellStyle::new().color(Color::rgb(0xff0000));
        let t = Table::new(["v"])
            .rows([["-5"], ["0"], ["10"]])
            .format_rule(0, FormatRule::when(Condition::Below(0.0), red))
            .format_rule(0, FormatRule::data_bar(Color::rgb(0x0000ff)))
            .format_rule(0, FormatRule::color_scale(Color::rgb(0x000000), Color::rgb(0xffffff)));
        assert_eq!(t.format_rules(0).len(), 3);
        let low = t.rule_look(0, "-5");
        assert_eq!(low.style.color, Some(Color::rgb(0xff0000)));
        assert_eq!(low.style.background, Some(Color::rgb(0x000000)));
        let high = t.rule_look(0, "10");
        assert_eq!(high.style.background, Some(Color::rgb(0xffffff)));
        let (len, from, _) = high.bar.expect("bar");
        assert!((from - 1.0 / 3.0).abs() < 1e-4 && (len - 2.0 / 3.0).abs() < 1e-4);
        assert!(t.rule_look(0, "text").bar.is_none());
        t.clear_format_rules(0);
        assert!(t.format_rules(0).is_empty());
    }

    #[test]
    fn find_steps_through_matches() {
        let t = Table::new(["Name", "Note"]).rows([["apple", "red"], ["pear", "green apple"], ["fig", "x"]]);
        t.set_find("APP");
        assert_eq!(t.find_matches(), vec![(0, 0), (1, 1)]);
        assert_eq!(t.find_next(), Some((0, 0)));
        assert_eq!(t.selected_rows(), vec![0]);
        assert_eq!(t.find_next(), Some((1, 1)));
        assert_eq!(t.find_next(), Some((0, 0)), "wraps around");
        assert_eq!(t.find_previous(), Some((1, 1)));
        t.set_find("");
        assert_eq!(t.find_next(), None);
    }
}
