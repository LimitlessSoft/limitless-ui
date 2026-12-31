//! The examples for accessibility: what screen readers are told, and how a
//! widget of your own takes part.

use limitless_ui::prelude::*;

use super::Variant;

pub const ACCESSIBILITY: &[Variant] = &[("Names", names), ("Your Own Widget", own_widget)];

fn names(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);

    // An icon says nothing to a screen reader: give it a name.
    let tools = Stack::horizontal().spacing(8.0);
    tools.add(&Button::from_icon(Icon::Plus).accessible_name("New file"));
    tools.add(&Button::from_icon(Icon::Search).accessible_name("Search in all files"));
    // A tooltip will do: it is the name of what has none, and describes the rest.
    let close = Button::from_icon(Icon::Close);
    Tooltip::attach(&close, "Close the file");
    tools.add(&close);
    // A named container is told as a group, others only pass on what they hold.
    list.add(&tools.accessible_name("File tools"));

    // The text beside a field is not part of it.
    let volume = Stack::horizontal().spacing(8.0).content_align(Align::Center);
    volume.add(&Label::new("Volume"));
    volume.add(&Slider::new(0.0, 100.0).value(40.0).format(|v| format!("{v:.0}%")).accessible_name("Volume"));
    list.add(&volume);

    let password = TextBox::new().password(true).placeholder("Password").width(220.0);
    list.add(&password.accessible_description("At least 12 characters. Read out as dots, never as text."));

    // A picture without a name is left out.
    let map = Drawing::new(220.0, 60.0, |canvas, area| {
        let theme = theme::current();
        canvas.fill_rounded_rect(area, theme.radius, theme.surface);
        canvas.fill_circle(Point::new(area.x + area.w / 2.0, area.y + area.h / 2.0), 8.0, theme.accent);
    });
    list.add(&map.accessible_name("Map with our office in the middle"));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);

// An icon says nothing to a screen reader: give it a name.
let tools = Stack::horizontal().spacing(8.0);
tools.add(&Button::from_icon(Icon::Plus).accessible_name("New file"));
tools.add(&Button::from_icon(Icon::Search).accessible_name("Search in all files"));
// A tooltip will do: it is the name of what has none, and describes the rest.
let close = Button::from_icon(Icon::Close);
Tooltip::attach(&close, "Close the file");
tools.add(&close);
// A named container is told as a group, others only pass on what they hold.
list.add(&tools.accessible_name("File tools"));

// The text beside a field is not part of it.
let volume = Stack::horizontal().spacing(8.0).content_align(Align::Center);
volume.add(&Label::new("Volume"));
volume.add(&Slider::new(0.0, 100.0).value(40.0).format(|v| format!("{v:.0}%")).accessible_name("Volume"));
list.add(&volume);

let password = TextBox::new().password(true).placeholder("Password").width(220.0);
list.add(&password.accessible_description("At least 12 characters. Read out as dots, never as text."));

// A picture without a name is left out.
let map = Drawing::new(220.0, 60.0, |canvas, area| {
    let theme = theme::current();
    canvas.fill_rounded_rect(area, theme.radius, theme.surface);
    canvas.fill_circle(Point::new(area.x + area.w / 2.0, area.y + area.h / 2.0), 8.0, theme.accent);
});
list.add(&map.accessible_name("Map with our office in the middle"));
panel.add_at(&list, 16.0, 16.0);"#
}

/// Ten dots, as many of them lit as its value.
#[derive(Clone)]
struct Dots(std::rc::Rc<(WidgetBase, std::cell::Cell<u32>)>);

const DOT: f32 = 24.0;

impl Dots {
    fn new(value: u32) -> Self {
        Dots(std::rc::Rc::new((WidgetBase::default(), std::cell::Cell::new(value))))
    }

    fn set(&self, value: f64) {
        self.0 .1.set(value.round().clamp(0.0, 10.0) as u32);
    }
}

impl Widget for Dots {
    fn base(&self) -> &WidgetBase {
        &self.0 .0
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = constraints.constrain(Size::new(10.0 * DOT, DOT));
        self.base().set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let (r, theme) = (self.rect(), theme::current());
        for i in 0..10 {
            let color = if i < self.0 .1.get() { theme.accent } else { theme.surface };
            let center = Point::new(r.x + (i as f32 + 0.5) * DOT, r.y + r.h / 2.0);
            canvas.fill_circle(center, DOT * 0.35, color);
        }
    }

    fn click(&self, _press: Point, release: Point, _out: &mut Vec<Action>) {
        self.set(((release.x - self.rect().x) / DOT).ceil().into());
    }

    /// What a screen reader is told.
    fn access_node(&self) -> Option<AccessNode> {
        let value = self.0 .1.get();
        let node = AccessNode::new(AccessRole::Slider).range(value.into(), 0.0, 10.0).step(1.0);
        Some(node.value(format!("{value} of 10")).adjustable())
    }

    /// And what it can do. Return false for what you don't handle.
    fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
        let value = f64::from(self.0 .1.get());
        match action {
            AccessAction::Increment => self.set(value + 1.0),
            AccessAction::Decrement => self.set(value - 1.0),
            AccessAction::SetNumber(to) => self.set(*to),
            _ => return false,
        }
        true
    }
}

fn own_widget(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    list.add(&Label::new("How spicy?"));
    list.add(&Dots::new(3).accessible_name("How spicy"));
    list.add(&Label::new("A screen reader calls this a slider, and can change it.").muted(true));
    panel.add_at(&list, 16.0, 16.0);

    r#"/// Ten dots, as many of them lit as its value.
#[derive(Clone)]
struct Dots(std::rc::Rc<(WidgetBase, std::cell::Cell<u32>)>);

const DOT: f32 = 24.0;

impl Dots {
    fn new(value: u32) -> Self {
        Dots(std::rc::Rc::new((WidgetBase::default(), std::cell::Cell::new(value))))
    }

    fn set(&self, value: f64) {
        self.0 .1.set(value.round().clamp(0.0, 10.0) as u32);
    }
}

impl Widget for Dots {
    fn base(&self) -> &WidgetBase {
        &self.0 .0
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = constraints.constrain(Size::new(10.0 * DOT, DOT));
        self.base().set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let (r, theme) = (self.rect(), theme::current());
        for i in 0..10 {
            let color = if i < self.0 .1.get() { theme.accent } else { theme.surface };
            let center = Point::new(r.x + (i as f32 + 0.5) * DOT, r.y + r.h / 2.0);
            canvas.fill_circle(center, DOT * 0.35, color);
        }
    }

    fn click(&self, _press: Point, release: Point, _out: &mut Vec<Action>) {
        self.set(((release.x - self.rect().x) / DOT).ceil().into());
    }

    /// What a screen reader is told.
    fn access_node(&self) -> Option<AccessNode> {
        let value = self.0 .1.get();
        let node = AccessNode::new(AccessRole::Slider).range(value.into(), 0.0, 10.0).step(1.0);
        Some(node.value(format!("{value} of 10")).adjustable())
    }

    /// And what it can do. Return false for what you don't handle.
    fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
        let value = f64::from(self.0 .1.get());
        match action {
            AccessAction::Increment => self.set(value + 1.0),
            AccessAction::Decrement => self.set(value - 1.0),
            AccessAction::SetNumber(to) => self.set(*to),
            _ => return false,
        }
        true
    }
}

let list = Stack::vertical().spacing(12.0);
list.add(&Label::new("How spicy?"));
list.add(&Dots::new(3).accessible_name("How spicy"));
list.add(&Label::new("A screen reader calls this a slider, and can change it.").muted(true));
panel.add_at(&list, 16.0, 16.0);"#
}
