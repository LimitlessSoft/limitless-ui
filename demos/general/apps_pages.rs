//! Full apps: small but complete programs built from the toolkit's widgets.

use std::cell::RefCell;
use std::rc::Rc;

use limitless_ui::prelude::*;

use super::Variant;

// ---------------------------------------------------------------- Calculator

pub const CALCULATOR: &[Variant] = &[("", calculator)];

/// The keypad, row by row.
const KEYS: [[&str; 4]; 5] = [
    ["C", "CE", "%", "÷"],
    ["7", "8", "9", "×"],
    ["4", "5", "6", "−"],
    ["1", "2", "3", "+"],
    ["±", "0", ".", "="],
];

fn calculator(panel: &Panel) -> &'static str {
    let calc = Rc::new(RefCell::new(Calc::default()));

    // The pending calculation above, the current number below it.
    let history = Label::new(" ").muted(true).align(Align::End);
    let display = Label::new("0").size(36.0).bold(true).align(Align::End);

    let keypad = Grid::new(4)
        .spacing(8.0)
        .default_column(GridTrack::Fixed(64.0))
        .default_row(GridTrack::Fixed(52.0))
        .fill_cells(true);
    for row in KEYS {
        for key in row {
            let variant = match key {
                "=" => ButtonVariant::Primary,
                "÷" | "×" | "−" | "+" => ButtonVariant::Secondary,
                "C" | "CE" | "%" | "±" => ButtonVariant::Outline,
                _ => ButtonVariant::Default,
            };
            let button = Button::new(key).variant(variant).size(ControlSize::Large);
            let (calc, history, display) = (calc.clone(), history.clone(), display.clone());
            button.on_click(move |_| {
                let mut calc = calc.borrow_mut();
                calc.press(key);
                display.set_text(calc.display.clone());
                history.set_text(if calc.history.is_empty() { " ".into() } else { calc.history.clone() });
            });
            keypad.add(&button);
        }
    }

    let screen = Stack::vertical().spacing(4.0).content_width(Sizing::Fill);
    screen.add(&history);
    screen.add(&display);
    let body = Stack::vertical().spacing(16.0).content_width(Sizing::Fill);
    body.add(&screen);
    body.add(&keypad);
    let card = Card::new().title("Calculator");
    card.add(&body);
    panel.add_at(&card, 16.0, 16.0);

    r#"// The keypad's buttons feed a small state machine (`Calc`, below);
// after each press the two labels show its state.
let calc = Rc::new(RefCell::new(Calc::default()));
let history = Label::new(" ").muted(true).align(Align::End);
let display = Label::new("0").size(36.0).bold(true).align(Align::End);

let keypad = Grid::new(4)
    .spacing(8.0)
    .default_column(GridTrack::Fixed(64.0))
    .default_row(GridTrack::Fixed(52.0))
    .fill_cells(true);
for row in KEYS {
    for key in row {
        let variant = match key {
            "=" => ButtonVariant::Primary,
            "÷" | "×" | "−" | "+" => ButtonVariant::Secondary,
            "C" | "CE" | "%" | "±" => ButtonVariant::Outline,
            _ => ButtonVariant::Default,
        };
        let button = Button::new(key).variant(variant).size(ControlSize::Large);
        let (calc, history, display) = (calc.clone(), history.clone(), display.clone());
        button.on_click(move |_| {
            let mut calc = calc.borrow_mut();
            calc.press(key);
            display.set_text(calc.display.clone());
            history.set_text(calc.history.clone());
        });
        keypad.add(&button);
    }
}

let screen = Stack::vertical().spacing(4.0).content_width(Sizing::Fill);
screen.add(&history);
screen.add(&display);
let body = Stack::vertical().spacing(16.0).content_width(Sizing::Fill);
body.add(&screen);
body.add(&keypad);
let card = Card::new().title("Calculator");
card.add(&body);
panel.add_at(&card, 16.0, 16.0);"#
}

/// A four-function calculator that works like a pocket one: operators
/// apply left to right, `=` repeats the last operation.
#[derive(Debug)]
struct Calc {
    /// What the big line shows: the number being typed, or a result.
    display: String,
    /// The calculation so far, e.g. "12 + ".
    history: String,
    /// The left operand and operator waiting for a right operand.
    pending: Option<(f64, &'static str)>,
    /// The operator and right operand `=` used last, to repeat it.
    last: Option<(&'static str, f64)>,
    /// The next digit starts a new number instead of extending this one.
    fresh: bool,
    /// Showing "Error": any key but C/CE starts over.
    error: bool,
}

impl Default for Calc {
    fn default() -> Self {
        Calc { display: "0".into(), history: String::new(), pending: None, last: None, fresh: true, error: false }
    }
}

impl Calc {
    fn press(&mut self, key: &'static str) {
        if self.error && key != "CE" {
            *self = Calc::default();
            if key == "C" {
                return;
            }
        }
        match key {
            "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => {
                if self.fresh || self.display == "0" {
                    self.display = key.into();
                } else if self.display.trim_start_matches('-').len() < 16 {
                    self.display.push_str(key);
                }
                self.fresh = false;
            }
            "." => {
                if self.fresh {
                    self.display = "0.".into();
                    self.fresh = false;
                } else if !self.display.contains('.') {
                    self.display.push('.');
                }
            }
            "C" => *self = Calc::default(),
            "CE" => {
                self.display = "0".into();
                self.fresh = true;
                self.error = false;
            }
            "±" => {
                if self.display != "0" {
                    self.display = match self.display.strip_prefix('-') {
                        Some(rest) => rest.into(),
                        None => format!("-{}", self.display),
                    };
                }
            }
            "%" => {
                // Of the left operand when one is waiting (50 + 10% = 55),
                // otherwise just a hundredth.
                let value = self.value();
                let base = match self.pending {
                    Some((left, "+" | "−")) => left,
                    _ => 1.0,
                };
                self.show(base * value / 100.0);
            }
            "+" | "−" | "×" | "÷" => {
                if let Some((left, op)) = self.pending {
                    if !self.fresh {
                        // "2 + 3 ×": finish 2 + 3 first.
                        let result = apply(left, op, self.value());
                        self.show(result);
                    }
                }
                if self.error {
                    return;
                }
                let left = self.value();
                self.pending = Some((left, key));
                self.history = format!("{} {key}", format_number(left));
                self.last = None;
                self.fresh = true;
            }
            "=" => {
                let (left, op, right) = match (self.pending.take(), self.last) {
                    (Some((left, op)), _) => (left, op, self.value()),
                    (None, Some((op, right))) => (self.value(), op, right),
                    (None, None) => return,
                };
                self.last = Some((op, right));
                self.history = format!("{} {op} {} =", format_number(left), format_number(right));
                let result = apply(left, op, right);
                self.show(result);
            }
            _ => {}
        }
    }

    /// The number on the display.
    fn value(&self) -> f64 {
        self.display.parse().unwrap_or(0.0)
    }

    /// Shows a result; the next digit starts a new number.
    fn show(&mut self, value: f64) {
        if value.is_finite() {
            self.display = format_number(value);
        } else {
            self.display = "Error".into();
            self.history.clear();
            self.pending = None;
            self.last = None;
            self.error = true;
        }
        self.fresh = true;
    }
}

fn apply(left: f64, op: &str, right: f64) -> f64 {
    match op {
        "+" => left + right,
        "−" => left - right,
        "×" => left * right,
        "÷" => left / right, // x / 0 is infinite: shown as "Error"
        _ => right,
    }
}

/// Up to 12 significant digits, without float noise (0.1 + 0.2 is 0.3)
/// or trailing zeros; very large or small numbers in exponent form.
fn format_number(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let magnitude = value.abs().log10().floor() as i32;
    if !(-9..16).contains(&magnitude) {
        let text = format!("{value:.6e}");
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        return format!("{mantissa}e{exponent}");
    }
    let decimals = (11 - magnitude).max(0) as usize;
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::Calc;

    /// The display after pressing `keys` (separated by spaces) on a new calculator.
    fn run(keys: &str) -> String {
        let mut calc = Calc::default();
        for key in keys.split(' ') {
            let key = super::KEYS.iter().flatten().find(|k| **k == key).expect(key);
            calc.press(key);
        }
        calc.display
    }

    #[test]
    fn arithmetic() {
        assert_eq!(run("1 2 + 3 0 ="), "42");
        assert_eq!(run("7 − 9 ="), "-2");
        assert_eq!(run("6 × 7 ="), "42");
        assert_eq!(run("1 ÷ 4 ="), "0.25");
        assert_eq!(run("0 . 1 + 0 . 2 ="), "0.3");
    }

    #[test]
    fn chaining_and_repeat() {
        assert_eq!(run("2 + 3 × 4 ="), "20"); // left to right, like a pocket calculator
        assert_eq!(run("2 + 3 = = ="), "11");
        assert_eq!(run("5 + 3 = 1 0 ="), "13"); // new number, same "+ 3"
        assert_eq!(run("9 + −"), "9"); // changing the operator keeps the number
    }

    #[test]
    fn editing_keys() {
        assert_eq!(run("5 ±"), "-5");
        assert_eq!(run("5 ± ±"), "5");
        assert_eq!(run("1 2 CE 3 + 4 ="), "7");
        assert_eq!(run("1 2 + 3 C"), "0");
        assert_eq!(run(". 5"), "0.5");
        assert_eq!(run("1 . . 5"), "1.5");
        assert_eq!(run("5 0 + 1 0 %"), "5");
        assert_eq!(run("5 0 + 1 0 % ="), "55");
    }

    #[test]
    fn division_by_zero() {
        assert_eq!(run("1 ÷ 0 ="), "Error");
        assert_eq!(run("1 ÷ 0 = 4"), "4");
    }
}
