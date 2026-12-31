//! The layout examples under "Containers" in the menu: stacks, grids,
//! flows, panels, cards, group boxes, expanders, splitters, dock panels,
//! scroll views and the small helpers (Center, AspectRatio).

use std::cell::RefCell;
use std::rc::Rc;

use limitless_ui::prelude::*;

use super::Variant;

/// The menu entries: title, icon and variants.
pub const LAYOUT_PAGES: &[(&str, Icon, &[Variant])] = &[
    ("Stack", Icon::Rows, STACKS),
    ("Grid", Icon::Table, GRIDS),
    ("Flow", Icon::Layout, FLOWS),
    ("Panel", Icon::Frame, PANELS),
    ("Card", Icon::Layers, CARDS),
    ("Group Box", Icon::Frame, GROUP_BOXES),
    ("Expander", Icon::ChevronDown, EXPANDERS),
    ("Splitter", Icon::Separator, SPLITTERS),
    ("Dock Panel", Icon::Window, DOCKS),
    ("Scroll View", Icon::Scroll, SCROLL_VIEWS),
    ("Center & Ratio", Icon::Image, CENTERS),
    ("Sidebar", Icon::Rows, SIDEBARS),
];

/// A filled box with a label in the middle, to show where space goes.
fn block(text: &str) -> Panel {
    let panel = Panel::new().surface().border(true);
    panel.add(&Center::new(&Label::new(text)));
    panel
}

/// A box of a fixed size whose one child fills it (examples that take all
/// the room they get need a limit inside the scrolling preview).
fn frame(w: f32, h: f32) -> Stack {
    Stack::vertical()
        .width(Sizing::Fixed(w))
        .height(Sizing::Fixed(h))
        .content_width(Sizing::Fill)
        .content_height(Sizing::Fill)
}

// ---------------------------------------------------------------- Stack

const STACKS: &[Variant] = &[("Justify", stack_justify), ("Grow", stack_grow), ("Reverse & dividers", stack_reverse)];

fn stack_justify(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    for (name, justify) in [
        ("Start", Justify::Start),
        ("Center", Justify::Center),
        ("End", Justify::End),
        ("SpaceBetween", Justify::SpaceBetween),
        ("SpaceAround", Justify::SpaceAround),
        ("SpaceEvenly", Justify::SpaceEvenly),
    ] {
        let row = Stack::horizontal()
            .width(Sizing::Fixed(480.0))
            .padding(6.0)
            .background(theme::current().surface)
            .justify(justify);
        for i in 1..=3 {
            row.add(&Button::new(format!("{name} {i}")));
        }
        list.add(&row);
    }
    panel.add_at(&list, 16.0, 16.0);

    r#"// Spread a stack's children along it. Needs room: a Fill or Fixed size.
for (name, justify) in [
    ("Start", Justify::Start),
    ("Center", Justify::Center),
    ("End", Justify::End),
    ("SpaceBetween", Justify::SpaceBetween),
    ("SpaceAround", Justify::SpaceAround),
    ("SpaceEvenly", Justify::SpaceEvenly),
] {
    let row = Stack::horizontal()
        .width(Sizing::Fixed(480.0))
        .padding(6.0)
        .background(theme::current().surface)
        .justify(justify);
    for i in 1..=3 {
        row.add(&Button::new(format!("{name} {i}")));
    }
    list.add(&row);
}"#
}

fn stack_grow(panel: &Panel) -> &'static str {
    // A toolbar: fixed buttons, and a search box that takes the rest.
    let bar = Stack::horizontal().width(Sizing::Fixed(520.0)).content_align(Align::Center);
    let search = TextBox::new().placeholder("Search...");
    bar.add(&Button::new("Back").with_icon(Icon::ChevronLeft));
    bar.add(&search);
    bar.add(&Button::new("Go"));
    bar.set_grow(&search, 1.0);

    // Weights share the leftover: 1 : 2 : 1.
    let weights =
        Stack::horizontal().width(Sizing::Fixed(520.0)).height(Sizing::Fixed(60.0)).content_height(Sizing::Fill);
    let (a, b, c) = (block("1"), block("2"), block("1"));
    weights.add(&a);
    weights.add(&b);
    weights.add(&c);
    weights.set_grow(&a, 1.0);
    weights.set_grow(&b, 2.0);
    weights.set_grow(&c, 1.0);

    let list = Stack::vertical().spacing(16.0);
    list.add(&bar);
    list.add(&weights);
    panel.add_at(&list, 16.0, 16.0);

    r#"// A toolbar: fixed buttons, and a search box that takes the rest.
let bar = Stack::horizontal()
    .width(Sizing::Fixed(520.0))
    .content_align(Align::Center);
let search = TextBox::new().placeholder("Search...");
bar.add(&Button::new("Back").with_icon(Icon::ChevronLeft));
bar.add(&search);
bar.add(&Button::new("Go"));
bar.set_grow(&search, 1.0);

// Weights share the leftover: 1 : 2 : 1.
let weights = Stack::horizontal()
    .width(Sizing::Fixed(520.0))
    .height(Sizing::Fixed(60.0))
    .content_height(Sizing::Fill);
weights.add(&a);
weights.add(&b);
weights.add(&c);
weights.set_grow(&a, 1.0);
weights.set_grow(&b, 2.0);
weights.set_grow(&c, 1.0);"#
}

fn stack_reverse(panel: &Panel) -> &'static str {
    // Newest first: added in order, shown last to first.
    let log = Stack::vertical()
        .reverse(true)
        .dividers(true)
        .spacing(12.0)
        .padding(8.0)
        .width(Sizing::Fixed(260.0))
        .content_width(Sizing::Fill)
        .background(theme::current().surface);
    for i in 1..=5 {
        log.add(&Label::new(format!("Event {i}")));
    }
    // Dividers work across too.
    let tools = Stack::horizontal().dividers(true).spacing(13.0).content_align(Align::Center);
    for name in ["Cut", "Copy", "Paste"] {
        tools.add(&Button::new(name));
    }
    let list = Stack::vertical().spacing(16.0);
    list.add(&log);
    list.add(&tools);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Newest first: added in order, shown last to first.
let log = Stack::vertical()
    .reverse(true)
    .dividers(true)
    .spacing(12.0)
    .padding(8.0)
    .width(Sizing::Fixed(260.0))
    .content_width(Sizing::Fill)
    .background(theme::current().surface);
for i in 1..=5 {
    log.add(&Label::new(format!("Event {i}")));
}
// Dividers work across too.
let tools = Stack::horizontal().dividers(true).spacing(13.0).content_align(Align::Center);
for name in ["Cut", "Copy", "Paste"] {
    tools.add(&Button::new(name));
}"#
}

// ---------------------------------------------------------------- Grid

const GRIDS: &[Variant] =
    &[("Spans", grid_spans), ("Form", grid_form), ("Auto columns", grid_auto), ("Align & lines", grid_align)];

fn grid_spans(panel: &Panel) -> &'static str {
    let grid = Grid::new(4)
        .spacing(8.0)
        .default_column(GridTrack::Fixed(100.0))
        .default_row(GridTrack::Fixed(50.0))
        .fill_cells(true);
    grid.add_span(&block("2 x 2"), 2, 2);
    grid.add(&block("a"));
    grid.add(&block("b"));
    grid.add_span(&block("2 wide"), 2, 1);
    grid.add_span(&block("4 wide"), 4, 1);
    // Put in a cell: the others flow around it.
    grid.add_cell(&block("fixed"), 3, 3);
    grid.add(&block("c"));
    panel.add_at(&grid, 16.0, 16.0);

    r#"let grid = Grid::new(4)
    .spacing(8.0)
    .default_column(GridTrack::Fixed(100.0))
    .default_row(GridTrack::Fixed(50.0))
    .fill_cells(true);
grid.add_span(&block("2 x 2"), 2, 2);
grid.add(&block("a"));
grid.add(&block("b"));
grid.add_span(&block("2 wide"), 2, 1);
grid.add_span(&block("4 wide"), 4, 1);
// Put in a cell: the others flow around it.
grid.add_cell(&block("fixed"), 3, 3);
grid.add(&block("c"));"#
}

fn grid_form(panel: &Panel) -> &'static str {
    // Labels as wide as the widest; the fields take the rest of 440px.
    let form = Grid::new(2).column(1, GridTrack::Weight(1.0)).cell_align(Align::Start, Align::Center).row_spacing(10.0);
    for (name, hint) in [("Name", "Ada Lovelace"), ("Email address", "ada@example.com"), ("Role", "Engineer")] {
        form.add(&Label::new(name));
        form.add(&TextBox::new().placeholder(hint));
    }
    form.add_span(&CheckBox::new("Send me the newsletter"), 2, 1);
    let holder = Stack::vertical().width(Sizing::Fixed(440.0)).content_width(Sizing::Fill);
    holder.add(&form);
    panel.add_at(&holder, 16.0, 16.0);

    r#"// Labels as wide as the widest; the fields take the rest of 440px.
let form = Grid::new(2)
    .column(1, GridTrack::Weight(1.0))
    .cell_align(Align::Start, Align::Center)
    .row_spacing(10.0);
for (name, hint) in [("Name", "Ada Lovelace"), ("Email address", "ada@example.com"), ("Role", "Engineer")] {
    form.add(&Label::new(name));
    form.add(&TextBox::new().placeholder(hint));
}
form.add_span(&CheckBox::new("Send me the newsletter"), 2, 1);
let holder = Stack::vertical().width(Sizing::Fixed(440.0)).content_width(Sizing::Fill);
holder.add(&form);"#
}

fn grid_auto(panel: &Panel) -> &'static str {
    // As many 140px+ columns as fit; resize the window to see it reflow.
    let gallery = Grid::auto_columns(140.0).spacing(10.0).default_row(GridTrack::Fixed(70.0));
    for i in 1..=10 {
        gallery.add(&block(&format!("Item {i}")));
    }
    let shape = Label::new("");
    let holder = Stack::vertical().width(Sizing::Fill).content_width(Sizing::Fill);
    holder.add(&gallery);
    holder.add(&shape);
    let g = gallery.clone();
    every(std::time::Duration::from_millis(250), move || {
        let (columns, rows) = g.shape();
        shape.set_text(format!("{columns} columns, {rows} rows"));
    });
    panel.add(&holder);

    r#"// As many 140px+ columns as fit; resize the window to see it reflow.
let gallery = Grid::auto_columns(140.0).spacing(10.0).default_row(GridTrack::Fixed(70.0));
for i in 1..=10 {
    gallery.add(&block(&format!("Item {i}")));
}
let holder = Stack::vertical().width(Sizing::Fill).content_width(Sizing::Fill);
holder.add(&gallery);
holder.add(&shape);
let g = gallery.clone();
every(Duration::from_millis(250), move || {
    let (columns, rows) = g.shape();
    shape.set_text(format!("{columns} columns, {rows} rows"));
});"#
}

fn grid_align(panel: &Panel) -> &'static str {
    let grid = Grid::new(3)
        .spacing(12.0)
        .columns([GridTrack::Fixed(120.0); 3])
        .row(0, GridTrack::Fixed(60.0))
        .row(1, GridTrack::Fixed(60.0))
        .cell_align(Align::Center, Align::Center)
        .lines(true);
    for i in 1..=6 {
        grid.add(&Button::new(format!("{i}")));
    }
    panel.add_at(&grid, 16.0, 16.0);

    r#"// Children centered in their cells, with a line around each cell.
let grid = Grid::new(3)
    .spacing(12.0)
    .columns([GridTrack::Fixed(120.0); 3])
    .row(0, GridTrack::Fixed(60.0))
    .row(1, GridTrack::Fixed(60.0))
    .cell_align(Align::Center, Align::Center)
    .lines(true);
for i in 1..=6 {
    grid.add(&Button::new(format!("{i}")));
}"#
}

// ---------------------------------------------------------------- Flow

const FLOWS: &[Variant] = &[("Justify", flow_justify), ("Align & lines", flow_align), ("Vertical", flow_vertical)];

const TAGS: [&str; 11] =
    ["rust", "gui", "software rendering", "winit", "layout", "themes", "widgets", "charts", "tables", "no gpu", "fast"];

fn flow_justify(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(16.0);
    for justify in [Justify::Center, Justify::SpaceBetween, Justify::End] {
        let tags = Flow::new().justify(justify).line_spacing(8.0);
        for tag in TAGS {
            tags.add(&Badge::new(tag));
        }
        let holder = Stack::vertical()
            .width(Sizing::Fixed(360.0))
            .content_width(Sizing::Fill)
            .background(theme::current().surface);
        holder.add(&tags);
        list.add(&holder);
    }
    panel.add_at(&list, 16.0, 16.0);

    r#"// Each line spread out; a justified flow takes all the width it gets.
for justify in [Justify::Center, Justify::SpaceBetween, Justify::End] {
    let tags = Flow::new().justify(justify).line_spacing(8.0);
    for tag in ["rust", "gui", "software rendering", /* ... */] {
        tags.add(&Badge::new(tag));
    }
    let holder = Stack::vertical()
        .width(Sizing::Fixed(360.0))
        .content_width(Sizing::Fill)
        .background(theme::current().surface);
    holder.add(&tags);
    list.add(&holder);
}"#
}

fn flow_align(panel: &Panel) -> &'static str {
    // Children of different heights at the bottom of each line, three to
    // a line however much room there is, with wide gaps between lines.
    let flow = Flow::new().align(Align::End).max_per_line(3).spacing(8.0).line_spacing(24.0);
    for (i, h) in [30.0, 60.0, 45.0, 20.0, 70.0, 40.0, 50.0].into_iter().enumerate() {
        let item = frame(90.0, h);
        item.add(&block(&format!("{}", i + 1)));
        flow.add(&item);
    }
    panel.add_at(&flow, 16.0, 16.0);

    r#"// Children of different heights at the bottom of each line, three to
// a line however much room there is, with wide gaps between lines.
let flow = Flow::new()
    .align(Align::End)
    .max_per_line(3)
    .spacing(8.0)
    .line_spacing(24.0);
for (i, h) in [30.0, 60.0, 45.0, 20.0, 70.0, 40.0, 50.0].into_iter().enumerate() {
    let item = Stack::vertical()
        .width(Sizing::Fixed(90.0))
        .height(Sizing::Fixed(h))
        .content_width(Sizing::Fill)
        .content_height(Sizing::Fill);
    item.add(&block(&format!("{}", i + 1)));
    flow.add(&item);
}"#
}

fn flow_vertical(panel: &Panel) -> &'static str {
    // Top to bottom, then a new column: like a file manager's list view.
    let files = Flow::vertical().spacing(4.0).line_spacing(24.0).align(Align::Start);
    for i in 1..=24 {
        files.add(&Label::new(format!("document-{i:02}.txt")));
    }
    let holder = frame(560.0, 200.0);
    holder.add(&files);
    panel.add_at(&holder, 16.0, 16.0);

    r#"// Top to bottom, then a new column: like a file manager's list view.
// A vertical flow needs a limited height to wrap.
let files = Flow::vertical().spacing(4.0).line_spacing(24.0).align(Align::Start);
for i in 1..=24 {
    files.add(&Label::new(format!("document-{i:02}.txt")));
}
let holder = Stack::vertical()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(200.0))
    .content_width(Sizing::Fill)
    .content_height(Sizing::Fill);
holder.add(&files);"#
}

// ---------------------------------------------------------------- Panel

const PANELS: &[Variant] = &[("Boxes", panel_boxes), ("Borders", borders), ("Shadows", shadows)];

fn borders(panel: &Panel) -> &'static str {
    let blue = theme::current().accent;
    let row = Flow::new().spacing(16.0);
    for (name, border) in [
        ("Thin", Border::from(true)),
        ("Thick", Border::all(3.0)),
        ("Dashed", Border::all(2.0).dashed().color(blue)),
        ("Own dashes", Border::all(1.0).dash(Dash::new(12.0, 4.0))),
        ("Below", Border::NONE.bottom(2.0).color(blue)),
        ("Left accent", Border::all(1.0).left(5.0).color(blue)),
    ] {
        let card = Card::new().border(border).shadow(false).width(Sizing::Fixed(150.0));
        card.add(&Label::new(name));
        row.add(&card);
    }
    let holder = Stack::vertical().width(Sizing::Fill).content_width(Sizing::Fill).padding(16.0);
    holder.add(&row);
    panel.add(&holder);

    r#"let blue = theme::current().accent;
let row = Flow::new().spacing(16.0);
for (name, border) in [
    ("Thin", Border::from(true)),
    ("Thick", Border::all(3.0)),
    ("Dashed", Border::all(2.0).dashed().color(blue)),
    ("Own dashes", Border::all(1.0).dash(Dash::new(12.0, 4.0))),
    ("Below", Border::NONE.bottom(2.0).color(blue)),
    ("Left accent", Border::all(1.0).left(5.0).color(blue)),
] {
    let card = Card::new().border(border).shadow(false).width(Sizing::Fixed(150.0));
    card.add(&Label::new(name));
    row.add(&card);
}"#
}

fn shadows(panel: &Panel) -> &'static str {
    let row = Flow::new().spacing(32.0).line_spacing(32.0);
    for (name, shadow) in [
        ("Raised", BoxShadow::Raised),
        ("Floating", BoxShadow::Floating),
        ("Soft and far", Shadow::new(16.0, 40.0, Color::rgba(0x000000, 160)).into()),
        ("Hard", Shadow::new(0.0, 0.0, theme::current().accent).offset(6.0, 6.0).into()),
        ("Glow", Shadow::new(0.0, 18.0, theme::current().accent).spread(1.0).into()),
    ] {
        let card = Card::new().shadow(shadow).width(Sizing::Fixed(150.0));
        card.add(&Label::new(name));
        row.add(&card);
    }
    let holder = Stack::vertical().width(Sizing::Fill).content_width(Sizing::Fill).padding(32.0);
    holder.add(&row);
    panel.add(&holder);

    r#"let row = Flow::new().spacing(32.0).line_spacing(32.0);
for (name, shadow) in [
    ("Raised", BoxShadow::Raised),
    ("Floating", BoxShadow::Floating),
    ("Soft and far", Shadow::new(16.0, 40.0, Color::rgba(0x000000, 160)).into()),
    ("Hard", Shadow::new(0.0, 0.0, theme::current().accent).offset(6.0, 6.0).into()),
    ("Glow", Shadow::new(0.0, 18.0, theme::current().accent).spread(1.0).into()),
] {
    let card = Card::new().shadow(shadow).width(Sizing::Fixed(150.0));
    card.add(&Label::new(name));
    row.add(&card);
}"#
}

fn panel_boxes(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(24.0);
    // Border and padding: children sit 12px in from the edges.
    let bordered = Panel::new().border(true).padding(12.0);
    bordered.add_at(&Label::new("Border + padding"), 0.0, 0.0);
    bordered.add_at(&Button::new("At 0, 30"), 0.0, 30.0);
    // A raised box: surface, shadow, big corners.
    let raised = Panel::new().surface().shadow(true).radius(12.0).padding(12.0);
    raised.add_at(&Label::new("Shadow + radius"), 0.0, 0.0);
    // Clipping: the button sticks out but is cut at the edge.
    let clipped = Panel::new().border_color(theme::current().accent).clip(true).padding(12.0);
    clipped.add_at(&Label::new("Clipped"), 0.0, 0.0);
    clipped.add_at(&Button::new("I stick out of the box"), 60.0, 40.0);
    for p in [&bordered, &raised, &clipped] {
        let holder = frame(170.0, 110.0);
        holder.add(p);
        row.add(&holder);
    }
    panel.add_at(&row, 16.0, 16.0);

    r#"// Border and padding: children sit 12px in from the edges.
let bordered = Panel::new().border(true).padding(12.0);
bordered.add_at(&Label::new("Border + padding"), 0.0, 0.0);
bordered.add_at(&Button::new("At 0, 30"), 0.0, 30.0);
// A raised box: surface, shadow, big corners.
let raised = Panel::new().surface().shadow(true).radius(12.0).padding(12.0);
raised.add_at(&Label::new("Shadow + radius"), 0.0, 0.0);
// Clipping: the button sticks out but is cut at the edge.
let clipped = Panel::new().border_color(theme::current().accent).clip(true).padding(12.0);
clipped.add_at(&Label::new("Clipped"), 0.0, 0.0);
clipped.add_at(&Button::new("I stick out of the box"), 60.0, 40.0);
// Each in a 170 x 110 box (a Panel fills the room it gets)."#
}

// ---------------------------------------------------------------- Card

const CARDS: &[Variant] = &[("Form", card_form), ("Grid of cards", card_grid), ("Border & corners", card_look)];

fn card_look(panel: &Panel) -> &'static str {
    let card = Card::new().title("Your own look").radius(16.0).border_color(theme::current().accent).shadow(false);
    card.add(&Label::new("Its own corners and border color."));
    panel.add_at(&card, 24.0, 24.0);

    r#"let card = Card::new().title("Your own look").radius(16.0).border_color(theme::current().accent).shadow(false);
card.add(&Label::new("Its own corners and border color."));"#
}

fn card_form(panel: &Panel) -> &'static str {
    let card = Card::new()
        .title("Create project")
        .description("Deploy your new project in one click.")
        .width(Sizing::Fixed(340.0))
        .fill_body(true);
    card.add(&Label::new("Name"));
    card.add(&TextBox::new().placeholder("Name of your project"));
    card.add(&Label::new("Framework"));
    card.add(&ComboBox::new(["limitless-ui", "Something else"]).selected(0));
    let buttons = Stack::horizontal().width(Sizing::Fill).justify(Justify::SpaceBetween);
    buttons.add(&Button::new("Cancel"));
    buttons.add(&Button::new("Deploy").variant(ButtonVariant::Primary));
    card.set_footer(&buttons);
    card.set_action(&Button::new("").with_icon(Icon::Close));
    panel.add_at(&card, 24.0, 24.0);

    r#"let card = Card::new()
    .title("Create project")
    .description("Deploy your new project in one click.")
    .width(Sizing::Fixed(340.0))
    .fill_body(true);
card.add(&Label::new("Name"));
card.add(&TextBox::new().placeholder("Name of your project"));
card.add(&Label::new("Framework"));
card.add(&ComboBox::new(["limitless-ui", "Something else"]).selected(0));
let buttons = Stack::horizontal().width(Sizing::Fill).justify(Justify::SpaceBetween);
buttons.add(&Button::new("Cancel"));
buttons.add(&Button::new("Deploy").variant(ButtonVariant::Primary));
card.set_footer(&buttons);
card.set_action(&Button::new("").with_icon(Icon::Close));"#
}

fn card_grid(panel: &Panel) -> &'static str {
    // Cards in a grid that reflows; plain cards without shadow or border.
    let grid = Grid::auto_columns(200.0).spacing(16.0);
    for (title, value, note) in [
        ("Revenue", "$45,231", "+20.1% from last month"),
        ("Subscriptions", "+2,350", "+180.1% from last month"),
        ("Sales", "+12,234", "+19% from last month"),
        ("Active now", "+573", "+201 since last hour"),
    ] {
        let card = Card::new().title(title).description(note).shadow(false);
        card.add(&Label::new(value).size(24.0));
        grid.add(&card);
    }
    let holder = Stack::vertical().width(Sizing::Fill).content_width(Sizing::Fill).padding(8.0);
    holder.add(&grid);
    panel.add(&holder);

    r#"// Cards in a grid that reflows; plain cards without a shadow.
let grid = Grid::auto_columns(200.0).spacing(16.0);
for (title, value, note) in [
    ("Revenue", "$45,231", "+20.1% from last month"),
    /* ... */
] {
    let card = Card::new().title(title).description(note).shadow(false);
    card.add(&Label::new(value).size(24.0));
    grid.add(&card);
}"#
}

// ---------------------------------------------------------------- Group box

const GROUP_BOXES: &[Variant] = &[("Group box", group_box)];

fn group_box(panel: &Panel) -> &'static str {
    let font = Stack::vertical();
    font.add(&CheckBox::new("Bold"));
    font.add(&CheckBox::new("Italic"));
    font.add(&CheckBox::new("Underline"));
    let size = Stack::vertical();
    size.add(&RadioGroup::new(Axis::Vertical, ["Small", "Medium", "Large"]));
    let row = Stack::horizontal().spacing(16.0);
    row.add(&GroupBox::new("Font", &font).width(Sizing::Fixed(160.0)));
    row.add(&GroupBox::new("Size", &size).width(Sizing::Fixed(160.0)));
    row.add(
        &GroupBox::new("Accent frame", &Label::new("Any child")).border_color(theme::current().accent).padding(20.0),
    );
    panel.add_at(&row, 16.0, 16.0);

    r#"let font = Stack::vertical();
font.add(&CheckBox::new("Bold"));
font.add(&CheckBox::new("Italic"));
font.add(&CheckBox::new("Underline"));
let size = Stack::vertical();
size.add(&RadioGroup::new(Axis::Vertical, ["Small", "Medium", "Large"]));
let row = Stack::horizontal().spacing(16.0);
row.add(&GroupBox::new("Font", &font).width(Sizing::Fixed(160.0)));
row.add(&GroupBox::new("Size", &size).width(Sizing::Fixed(160.0)));
row.add(
    &GroupBox::new("Accent frame", &Label::new("Any child"))
        .border_color(theme::current().accent)
        .padding(20.0),
);"#
}

// ---------------------------------------------------------------- Expander

const EXPANDERS: &[Variant] = &[("Basic", expander_basic), ("Styles", expander_styles)];

fn expander_basic(panel: &Panel) -> &'static str {
    let options = Stack::vertical();
    options.add(&Switch::new("Verbose logging"));
    options.add(&Switch::new("Experimental features"));
    options.add(&NumberBox::new());
    let more = Expander::new("Advanced options", &options).width(Sizing::Fixed(320.0));
    let status = Label::new("Closed");
    let s = status.clone();
    more.on_toggle(move |_, open| s.set_text(if open { "Open" } else { "Closed" }));
    let list = Stack::vertical().spacing(12.0);
    list.add(&more);
    list.add(&status);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Click the header (or Tab to it and press Space) to open it.
let options = Stack::vertical();
options.add(&Switch::new("Verbose logging"));
options.add(&Switch::new("Experimental features"));
options.add(&NumberBox::new());
let more = Expander::new("Advanced options", &options).width(Sizing::Fixed(320.0));
let s = status.clone();
more.on_toggle(move |_, open| s.set_text(if open { "Open" } else { "Closed" }));"#
}

fn expander_styles(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(8.0).width(Sizing::Fixed(360.0)).content_width(Sizing::Fill);
    // Open from the start, with an icon.
    list.add(
        &Expander::new("Notifications", &Label::new("You have 3 unread messages.")).icon(Icon::Bell).expanded(true),
    );
    // No box: just the header line, like a FAQ.
    for (q, a) in [
        ("Is it free?", "For open source projects and small companies."),
        ("Does it need a GPU?", "No, it can also draw on the CPU."),
    ] {
        list.add(&Expander::new(q, &Label::new(a)).bordered(false));
    }
    // Opens at once, without sliding.
    list.add(&Expander::new("No animation", &Label::new("Snap!")).animated(false));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(8.0).width(Sizing::Fixed(360.0)).content_width(Sizing::Fill);
// Open from the start, with an icon.
list.add(
    &Expander::new("Notifications", &Label::new("You have 3 unread messages."))
        .icon(Icon::Bell)
        .expanded(true),
);
// No box: just the header line, like a FAQ.
for (q, a) in [("Is it free?", "For open source projects and small companies."), /* ... */] {
    list.add(&Expander::new(q, &Label::new(a)).bordered(false));
}
// Opens at once, without sliding.
list.add(&Expander::new("No animation", &Label::new("Snap!")).animated(false));"#
}

// ---------------------------------------------------------------- Splitter

const SPLITTERS: &[Variant] = &[("Side by side", splitter_horizontal), ("Nested", splitter_nested)];

fn splitter_horizontal(panel: &Panel) -> &'static str {
    let split = Splitter::horizontal(&block("Files"), &block("Editor"))
        .first_size(180.0)
        .min_sizes(100.0, 150.0)
        .collapsible(true);
    let status = Label::new("Drag the divider; drag it to the edge to collapse a pane");
    let s = status.clone();
    split.on_change(move |split, size| match split.collapsed() {
        Some(SplitPane::First) => s.set_text("Files collapsed: click the divider"),
        Some(SplitPane::Second) => s.set_text("Editor collapsed: click the divider"),
        None => s.set_text(format!("Files pane: {size:.0}px")),
    });
    let holder = frame(560.0, 240.0);
    holder.add(&split);
    let list = Stack::vertical().spacing(8.0);
    list.add(&holder);
    list.add(&status);
    panel.add_at(&list, 16.0, 16.0);

    r#"// The files pane keeps 180px as the window resizes; dragging it
// below half its minimum collapses it.
let split = Splitter::horizontal(&files, &editor)
    .first_size(180.0)
    .min_sizes(100.0, 150.0)
    .collapsible(true);
let s = status.clone();
split.on_change(move |split, size| match split.collapsed() {
    Some(SplitPane::First) => s.set_text("Files collapsed: click the divider"),
    Some(SplitPane::Second) => s.set_text("Editor collapsed: click the divider"),
    None => s.set_text(format!("Files pane: {size:.0}px")),
});"#
}

fn splitter_nested(panel: &Panel) -> &'static str {
    // An IDE: sidebar | (editor over terminal).
    let right = Splitter::vertical(&block("Editor"), &block("Terminal")).second_size(80.0).collapsible(true);
    let split = Splitter::horizontal(&block("Sidebar"), &right).ratio(0.3).divider(4.0);
    let holder = frame(560.0, 300.0);
    holder.add(&split);
    let buttons = Stack::horizontal();
    let hide = Button::new("Hide terminal");
    let show = Button::new("Show terminal");
    let r = right.clone();
    hide.on_click(move |_| r.collapse(SplitPane::Second));
    let r = right.clone();
    show.on_click(move |_| r.expand());
    buttons.add(&hide);
    buttons.add(&show);
    let list = Stack::vertical().spacing(8.0);
    list.add(&holder);
    list.add(&buttons);
    panel.add_at(&list, 16.0, 16.0);

    r#"// An IDE: sidebar | (editor over terminal).
let right = Splitter::vertical(&editor, &terminal)
    .second_size(80.0) // the terminal keeps its height
    .collapsible(true);
let split = Splitter::horizontal(&sidebar, &right).ratio(0.3).divider(4.0);
let r = right.clone();
hide.on_click(move |_| r.collapse(SplitPane::Second));
let r = right.clone();
show.on_click(move |_| r.expand());"#
}

// ---------------------------------------------------------------- Dock panel

const DOCKS: &[Variant] = &[("Collapsible sides", dock_collapse)];

fn dock_collapse(panel: &Panel) -> &'static str {
    let dock = DockPanel::new().collapsible(true);
    let (top, left, right, fill) = (block("Toolbar"), block("Explorer"), block("Outline"), block("Content"));
    dock.add_docked(&top, Dock::Top);
    dock.set_size(&top, 44.0);
    dock.add_docked(&left, Dock::Left);
    dock.set_size(&left, 140.0);
    dock.set_max_size(&left, 260.0);
    dock.add_docked(&right, Dock::Right);
    dock.set_size(&right, 120.0);
    dock.add(&fill);
    let status = Label::new("Drag a side into the edge to collapse it");
    let s = status.clone();
    dock.on_collapse(move |_, collapsed| {
        s.set_text(if collapsed { "Collapsed: click the strip to open it" } else { "Opened" })
    });
    let toggle = Button::new("Toggle explorer");
    let (d, l) = (dock.clone(), left.clone());
    toggle.on_click(move |_| d.toggle_collapsed(&l));
    let holder = frame(560.0, 280.0);
    holder.add(&dock);
    let list = Stack::vertical().spacing(8.0);
    list.add(&holder);
    list.add(&toggle);
    list.add(&status);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Drag a side below half its minimum size to collapse it to a strip;
// click the strip (or drag it out) to bring it back.
let dock = DockPanel::new().collapsible(true);
dock.add_docked(&top, Dock::Top);
dock.set_size(&top, 44.0);
dock.add_docked(&left, Dock::Left);
dock.set_size(&left, 140.0);
dock.set_max_size(&left, 260.0);
dock.add_docked(&right, Dock::Right);
dock.set_size(&right, 120.0);
dock.add(&fill);
dock.on_collapse(move |_, collapsed| {
    s.set_text(if collapsed { "Collapsed: click the strip to open it" } else { "Opened" })
});
let (d, l) = (dock.clone(), left.clone());
toggle.on_click(move |_| d.toggle_collapsed(&l));"#
}

// ---------------------------------------------------------------- Scroll view

const SCROLL_VIEWS: &[Variant] = &[
    ("Basic", scroll_basic),
    ("Smooth & drag", scroll_smooth),
    ("Both ways", scroll_both),
    ("Scroll to", scroll_to_widget),
];

fn scroll_basic(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    for i in 1..=50 {
        list.add(&Label::new(format!("Line {i}")));
    }
    let view = ScrollView::new(&list).width(Sizing::Fixed(220.0)).height(Sizing::Fixed(240.0));
    panel.add_at(&view, 16.0, 16.0);

    r#"let list = Stack::vertical();
for i in 1..=50 {
    list.add(&Label::new(format!("Line {i}")));
}
let view = ScrollView::new(&list).width(Sizing::Fixed(220.0)).height(Sizing::Fixed(240.0));
panel.add_at(&view, 16.0, 16.0);"#
}

fn scroll_smooth(panel: &Panel) -> &'static str {
    let list = Stack::vertical().dividers(true).content_width(Sizing::Fill).width(Sizing::Fill);
    for i in 1..=80 {
        list.add(&Label::new(format!("Message {i}")));
    }
    // Glides with the wheel; drag the content and fling it; shaded edges
    // show there is more; no scrollbar.
    let view = ScrollView::new(&list)
        .smooth(true)
        .drag_to_scroll(true)
        .edge_shadows(true)
        .scrollbars(ScrollBars::Hidden)
        .width(Sizing::Fixed(260.0))
        .height(Sizing::Fixed(260.0));
    let position = Label::new("At the top");
    let p = position.clone();
    view.on_scroll(move |view, offset| {
        p.set_text(format!("{:.0}px down ({:.0}%)", offset.y, view.progress().y * 100.0))
    });
    let list2 = Stack::vertical().spacing(8.0);
    list2.add(&view);
    list2.add(&position);
    panel.add_at(&list2, 16.0, 16.0);

    r#"// Glides with the wheel; drag the content and fling it; shaded edges
// show there is more; no scrollbar.
let view = ScrollView::new(&list)
    .smooth(true)
    .drag_to_scroll(true)
    .edge_shadows(true)
    .scrollbars(ScrollBars::Hidden)
    .width(Sizing::Fixed(260.0))
    .height(Sizing::Fixed(260.0));
let p = position.clone();
view.on_scroll(move |view, offset| {
    p.set_text(format!("{:.0}px down ({:.0}%)", offset.y, view.progress().y * 100.0))
});"#
}

fn scroll_both(panel: &Panel) -> &'static str {
    // A big grid, scrolled both ways; bars always shown. Shift+wheel
    // scrolls sideways.
    let cells = Grid::new(20).spacing(4.0).lines(true);
    for r in 0..30 {
        for c in 0..20 {
            cells.add(&Label::new(format!("R{r}C{c}")));
        }
    }
    let view = ScrollView::new(&cells)
        .both()
        .scrollbars(ScrollBars::Always)
        .wheel_speed(2.0)
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(260.0));
    panel.add_at(&view, 16.0, 16.0);

    r#"// A big grid, scrolled both ways; bars always shown. Shift+wheel
// scrolls sideways.
let cells = Grid::new(20).spacing(4.0).lines(true);
for r in 0..30 {
    for c in 0..20 {
        cells.add(&Label::new(format!("R{r}C{c}")));
    }
}
let view = ScrollView::new(&cells)
    .both()
    .scrollbars(ScrollBars::Always)
    .wheel_speed(2.0)
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(260.0));"#
}

fn scroll_to_widget(panel: &Panel) -> &'static str {
    let list = Stack::vertical().content_width(Sizing::Fill).width(Sizing::Fill);
    let mut rows = Vec::new();
    for i in 1..=100 {
        let row = Label::new(format!("Row {i}"));
        list.add(&row);
        rows.push(row);
    }
    let view = ScrollView::new(&list).smooth(true).width(Sizing::Fixed(240.0)).height(Sizing::Fixed(240.0));
    let buttons = Flow::new().padding(0.0);
    for (title, index, align) in [
        ("Row 50 to the top", 49, Align::Start),
        ("Row 75 to the middle", 74, Align::Center),
        ("Row 10 to the bottom", 9, Align::End),
    ] {
        let (v, row) = (view.clone(), rows[index].clone());
        let button = Button::new(title);
        button.on_click(move |_| v.scroll_to_widget(&row, align));
        buttons.add(&button);
    }
    let (top, end) = (Button::new("Top"), Button::new("End"));
    let v = view.clone();
    top.on_click(move |_| v.scroll_to_top());
    let v = view.clone();
    end.on_click(move |_| v.smooth_scroll_to(0.0, f32::INFINITY));
    buttons.add(&top);
    buttons.add(&end);
    let column = Stack::vertical().spacing(8.0);
    column.add(&buttons);
    column.add(&view);
    panel.add_at(&column, 16.0, 16.0);

    r#"// Bring a widget inside the content to the top, middle or bottom.
let view = ScrollView::new(&list)
    .smooth(true)
    .width(Sizing::Fixed(240.0))
    .height(Sizing::Fixed(240.0));
for (title, index, align) in [
    ("Row 50 to the top", 49, Align::Start),
    ("Row 75 to the middle", 74, Align::Center),
    ("Row 10 to the bottom", 9, Align::End),
] {
    let (v, row) = (view.clone(), rows[index].clone());
    let button = Button::new(title);
    button.on_click(move |_| v.scroll_to_widget(&row, align));
    buttons.add(&button);
}
let v = view.clone();
top.on_click(move |_| v.scroll_to_top());
let v = view.clone();
end.on_click(move |_| v.smooth_scroll_to(0.0, f32::INFINITY));"#
}

// ---------------------------------------------------------------- Center & ratio

const CENTERS: &[Variant] = &[("Center & AspectRatio", center_ratio)];

fn center_ratio(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(16.0);
    // Centered in a 200 x 140 box, and pinned to its corners.
    let middle = frame(200.0, 140.0).background(theme::current().surface);
    middle.add(&Center::new(&Button::new("Centered")));
    let box_ = Panel::new().surface().border(true);
    box_.add(&Center::new(&Badge::new("top right")).align(Align::End, Align::Start));
    box_.add(&Center::new(&Badge::new("bottom left")).align(Align::Start, Align::End));
    let corners = frame(200.0, 140.0);
    corners.add(&box_);
    row.add(&middle);
    row.add(&corners);

    // 16:9 at most 320px wide, whatever room it gets.
    let video = AspectRatio::new(16.0 / 9.0, &block("16 : 9")).max_width(320.0);
    let square = AspectRatio::new(1.0, &block("1 : 1")).max_width(120.0);
    let list = Stack::vertical().spacing(16.0);
    list.add(&row);
    list.add(&video);
    list.add(&square);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Centered in a 200 x 140 box, and pinned to its corners.
let middle = Stack::vertical()
    .width(Sizing::Fixed(200.0))
    .height(Sizing::Fixed(140.0))
    .content_width(Sizing::Fill)
    .content_height(Sizing::Fill)
    .background(theme::current().surface);
middle.add(&Center::new(&Button::new("Centered")));
let box_ = Panel::new().surface().border(true);
box_.add(&Center::new(&Badge::new("top right")).align(Align::End, Align::Start));
box_.add(&Center::new(&Badge::new("bottom left")).align(Align::Start, Align::End));

// 16:9 at most 320px wide, whatever room it gets.
let video = AspectRatio::new(16.0 / 9.0, &block("16 : 9")).max_width(320.0);
let square = AspectRatio::new(1.0, &block("1 : 1")).max_width(120.0);"#
}

// ---------------------------------------------------------------- Sidebar

const SIDEBARS: &[Variant] = &[("Theme colors", sidebar), ("Own colors", sidebar_colors)];

fn sidebar(panel: &Panel) -> &'static str {
    let side = Stack::vertical().width(Sizing::Fixed(200.0)).padding(8.0).spacing(4.0);
    let status = Label::new("Click an entry, or use Tab and Enter.").muted(true);
    let open = Rc::new(RefCell::new(NavItem::new("")));
    for (name, icon) in [("Inbox", Icon::Bell), ("Projects", Icon::Layout), ("A name that is too long", Icon::Layers)] {
        let item = NavItem::new(name).icon(icon);
        let (open, status) = (open.clone(), status.clone());
        item.on_click(move |item| {
            // One at a time: the last one gives way.
            open.replace(item.clone()).set_selected(false);
            item.set_selected(true);
            status.set_text(format!("Opened {}", item.text()));
        });
        side.add(&item);
    }
    let row = Stack::horizontal().spacing(20.0);
    row.add(&side);
    row.add(&status);
    panel.add_at(&row, 16.0, 16.0);

    r#"let side = Stack::vertical().width(Sizing::Fixed(200.0)).padding(8.0).spacing(4.0);
let status = Label::new("Click an entry, or use Tab and Enter.").muted(true);
let open = Rc::new(RefCell::new(NavItem::new("")));
for (name, icon) in [("Inbox", Icon::Bell), ("Projects", Icon::Layout), ("A name that is too long", Icon::Layers)] {
    let item = NavItem::new(name).icon(icon);
    let (open, status) = (open.clone(), status.clone());
    item.on_click(move |item| {
        // One at a time: the last one gives way.
        open.replace(item.clone()).set_selected(false);
        item.set_selected(true);
        status.set_text(format!("Opened {}", item.text()));
    });
    side.add(&item);
}"#
}

fn sidebar_colors(panel: &Panel) -> &'static str {
    let colors = NavColors {
        text: Color::rgb(0xC3D5CE),
        hover: Color::rgb(0x1A3E36),
        selected: Color::rgb(0x214E44),
        selected_text: Color::rgb(0xFFFFFF),
    };
    let side = Stack::vertical()
        .width(Sizing::Fixed(200.0))
        .padding(8.0)
        .spacing(4.0)
        .background(Color::rgb(0x122E28))
        .radius(0.0);
    let status = Label::new("Click an entry, or use Tab and Enter.").muted(true);
    let open = Rc::new(RefCell::new(NavItem::new("")));
    for (name, icon) in [("Inbox", Icon::Bell), ("Projects", Icon::Layout), ("A name that is too long", Icon::Layers)] {
        let item = NavItem::new(name).icon(icon).colors(colors);
        let (open, status) = (open.clone(), status.clone());
        item.on_click(move |item| {
            // One at a time: the last one gives way.
            open.replace(item.clone()).set_selected(false);
            item.set_selected(true);
            status.set_text(format!("Opened {}", item.text()));
        });
        side.add(&item);
    }
    let row = Stack::horizontal().spacing(20.0);
    row.add(&side);
    row.add(&status);
    panel.add_at(&row, 16.0, 16.0);

    r#"let colors = NavColors {
    text: Color::rgb(0xC3D5CE),
    hover: Color::rgb(0x1A3E36),
    selected: Color::rgb(0x214E44),
    selected_text: Color::rgb(0xFFFFFF),
};
let side = Stack::vertical().width(Sizing::Fixed(200.0)).padding(8.0).spacing(4.0).background(Color::rgb(0x122E28)).radius(0.0);
let status = Label::new("Click an entry, or use Tab and Enter.").muted(true);
let open = Rc::new(RefCell::new(NavItem::new("")));
for (name, icon) in [("Inbox", Icon::Bell), ("Projects", Icon::Layout), ("A name that is too long", Icon::Layers)] {
    let item = NavItem::new(name).icon(icon).colors(colors);
    let (open, status) = (open.clone(), status.clone());
    item.on_click(move |item| {
        // One at a time: the last one gives way.
        open.replace(item.clone()).set_selected(false);
        item.set_selected(true);
        status.set_text(format!("Opened {}", item.text()));
    });
    side.add(&item);
}"#
}
