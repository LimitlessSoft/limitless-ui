//! The "Data Grid" examples: `Table` features beyond the basics (see
//! "Tables"): value formats, conditional formatting, group totals, the
//! header menu, spreadsheet-style editing, find, cell kinds, row buttons
//! and exports.

use limitless_ui::prelude::*;

use super::Variant;

/// The menu entry's variants.
pub const DATA_GRID: &[Variant] = &[
    ("Formats", grid_formats),
    ("Conditional", grid_conditional),
    ("Group Totals", grid_aggregates),
    ("Header Menu", grid_header_menu),
    ("Spreadsheet", grid_spreadsheet),
    ("Find", grid_find),
    ("Cell Kinds", grid_cell_kinds),
    ("Row Actions", grid_row_actions),
    ("Export", grid_export),
];

fn grid_formats(panel: &Panel) -> &'static str {
    // Formats change how values look; sorting, copying and editing use the
    // stored text. The footer sums columns up with aggregates.
    let table = Table::new(["Product", "Price", "Margin", "Released", "Download", "Weight"])
        .rows([
            ["Laptop", "1299.5", "0.183", "2024-03-09", "2147483648", "1.4"],
            ["Phone", "799", "0.27", "2023-09-22", "734003200", "0.19"],
            ["Monitor", "349.99", "0.121", "2022-11-30", "52428800", "5.2"],
            ["Keyboard", "89", "0.35", "2021-06-15", "1536", "0.9"],
        ])
        .column_format(1, CellFormat::currency("$", 2))
        .column_format(2, CellFormat::percent(1))
        .column_format(3, CellFormat::date("D MMM YYYY"))
        .column_format(4, CellFormat::Bytes)
        .column_format(5, CellFormat::affix("", " kg"))
        .column_type(1, ColumnType::Number)
        .column_type(3, ColumnType::Date)
        .column_align(1, Align::End)
        .column_align(2, Align::End)
        .column_aggregate(0, Aggregate::Count)
        .column_aggregate(1, Aggregate::Sum)
        .column_aggregate(2, Aggregate::Average)
        .width(Sizing::Fixed(640.0))
        .height(Sizing::Fixed(200.0));
    panel.add_at(&table, 16.0, 16.0);

    r##"// Formats change how values look; sorting, copying and editing use the
// stored text. The footer sums columns up with aggregates.
let table = Table::new(["Product", "Price", "Margin", "Released", "Download", "Weight"])
    .rows([
        ["Laptop", "1299.5", "0.183", "2024-03-09", "2147483648", "1.4"],
        ["Phone", "799", "0.27", "2023-09-22", "734003200", "0.19"],
        ["Monitor", "349.99", "0.121", "2022-11-30", "52428800", "5.2"],
        ["Keyboard", "89", "0.35", "2021-06-15", "1536", "0.9"],
    ])
    .column_format(1, CellFormat::currency("$", 2))
    .column_format(2, CellFormat::percent(1))
    .column_format(3, CellFormat::date("D MMM YYYY"))
    .column_format(4, CellFormat::Bytes)
    .column_format(5, CellFormat::affix("", " kg"))
    .column_type(1, ColumnType::Number)
    .column_type(3, ColumnType::Date)
    .column_align(1, Align::End)
    .column_align(2, Align::End)
    .column_aggregate(0, Aggregate::Count)
    .column_aggregate(1, Aggregate::Sum)
    .column_aggregate(2, Aggregate::Average)
    .width(Sizing::Fixed(640.0))
    .height(Sizing::Fixed(200.0));
panel.add_at(&table, 16.0, 16.0);"##
}

fn grid_conditional(panel: &Panel) -> &'static str {
    // Rules style cells by their values: colors for gains and losses, bars
    // for volume, a color scale for the score; statuses as badges.
    let loss = CellStyle::new().color(Color::rgb(0xe05252)).bold(true);
    let gain = CellStyle::new().color(Color::rgb(0x3fb950));
    let table = Table::new(["Ticker", "Change %", "Volume", "Score", "Status"])
        .rows([
            ["ACME", "2.4", "1200", "91", "Buy"],
            ["BOLT", "-1.8", "5400", "45", "Sell"],
            ["CORE", "0.3", "800", "67", "Hold"],
            ["DYNA", "-4.2", "9100", "12", "Sell"],
            ["ECHO", "5.9", "3000", "78", "Buy"],
        ])
        .format_rule(1, FormatRule::when(Condition::Below(0.0), loss))
        .format_rule(1, FormatRule::when(Condition::Above(0.0), gain))
        .format_rule(2, FormatRule::data_bar(Color::rgba(0x3b82f6, 110)))
        .format_rule(3, FormatRule::color_scale(Color::rgba(0xd9534f, 130), Color::rgba(0x22a06b, 130)))
        .column_format(2, CellFormat::number(0))
        .column_kind(4, CellKind::Badge)
        .column_type(1, ColumnType::Number)
        .column_align(1, Align::End)
        .column_align(2, Align::End)
        .column_align(3, Align::End)
        .column_width(2, 110.0)
        .width(Sizing::Fixed(520.0))
        .height(Sizing::Fixed(200.0));
    panel.add_at(&table, 16.0, 16.0);

    r##"// Rules style cells by their values: colors for gains and losses, bars
// for volume, a color scale for the score; statuses as badges.
let loss = CellStyle::new().color(Color::rgb(0xe05252)).bold(true);
let gain = CellStyle::new().color(Color::rgb(0x3fb950));
let table = Table::new(["Ticker", "Change %", "Volume", "Score", "Status"])
    .rows([
        ["ACME", "2.4", "1200", "91", "Buy"],
        ["BOLT", "-1.8", "5400", "45", "Sell"],
        ["CORE", "0.3", "800", "67", "Hold"],
        ["DYNA", "-4.2", "9100", "12", "Sell"],
        ["ECHO", "5.9", "3000", "78", "Buy"],
    ])
    .format_rule(1, FormatRule::when(Condition::Below(0.0), loss))
    .format_rule(1, FormatRule::when(Condition::Above(0.0), gain))
    .format_rule(2, FormatRule::data_bar(Color::rgba(0x3b82f6, 110)))
    .format_rule(3, FormatRule::color_scale(Color::rgba(0xd9534f, 130), Color::rgba(0x22a06b, 130)))
    .column_format(2, CellFormat::number(0))
    .column_kind(4, CellKind::Badge)
    .column_type(1, ColumnType::Number)
    .column_align(1, Align::End)
    .column_align(2, Align::End)
    .column_align(3, Align::End)
    .column_width(2, 110.0)
    .width(Sizing::Fixed(520.0))
    .height(Sizing::Fixed(200.0));
panel.add_at(&table, 16.0, 16.0);"##
}

fn grid_aggregates(panel: &Panel) -> &'static str {
    // Grouped by team: each group row shows its own totals under the
    // columns; the footer shows them for every row. Click a group to fold it.
    let table = Table::new(["Name", "Team", "Goals", "Rating", "Salary"])
        .rows([
            ["Ana", "Red", "12", "7.8", "52000"],
            ["Bo", "Blue", "4", "6.9", "38000"],
            ["Cy", "Red", "9", "7.1", "47000"],
            ["Di", "Blue", "15", "8.4", "61000"],
            ["Eve", "Green", "7", "7.5", "44000"],
            ["Fil", "Red", "2", "6.2", "31000"],
            ["Gus", "Green", "11", "8.0", "55000"],
        ])
        .group_by(Some(1))
        .column_type(2, ColumnType::Number)
        .column_aggregate(2, Aggregate::Sum)
        .column_aggregate(3, Aggregate::Average)
        .column_aggregate(4, Aggregate::Max)
        .column_format(4, CellFormat::currency("€", 0))
        .column_align(2, Align::End)
        .column_align(3, Align::End)
        .column_align(4, Align::End)
        .column_width(2, 90.0)
        .column_width(3, 90.0)
        .column_width(4, 120.0)
        .width(Sizing::Fixed(520.0))
        .height(Sizing::Fixed(300.0));
    panel.add_at(&table, 16.0, 16.0);

    r##"// Grouped by team: each group row shows its own totals under the
// columns; the footer shows them for every row. Click a group to fold it.
let table = Table::new(["Name", "Team", "Goals", "Rating", "Salary"])
    .rows([
        ["Ana", "Red", "12", "7.8", "52000"],
        ["Bo", "Blue", "4", "6.9", "38000"],
        ["Cy", "Red", "9", "7.1", "47000"],
        ["Di", "Blue", "15", "8.4", "61000"],
        ["Eve", "Green", "7", "7.5", "44000"],
        ["Fil", "Red", "2", "6.2", "31000"],
        ["Gus", "Green", "11", "8.0", "55000"],
    ])
    .group_by(Some(1))
    .column_type(2, ColumnType::Number)
    .column_aggregate(2, Aggregate::Sum)
    .column_aggregate(3, Aggregate::Average)
    .column_aggregate(4, Aggregate::Max)
    .column_format(4, CellFormat::currency("€", 0))
    .column_align(2, Align::End)
    .column_align(3, Align::End)
    .column_align(4, Align::End)
    .column_width(2, 90.0)
    .column_width(3, 90.0)
    .column_width(4, 120.0)
    .width(Sizing::Fixed(520.0))
    .height(Sizing::Fixed(300.0));
panel.add_at(&table, 16.0, 16.0);"##
}

fn grid_header_menu(panel: &Panel) -> &'static str {
    // Right-click a column title: sort, filter by value (a funnel marks
    // filtered columns), group by it, fit, freeze or hide it, or pick the
    // columns shown. Continent starts filtered to Europe and Asia.
    let list = Stack::vertical();
    let table = Table::new(["City", "Country", "Continent", "Population (k)"])
        .rows([
            ["Tokyo", "Japan", "Asia", "37400"],
            ["Delhi", "India", "Asia", "31200"],
            ["Belgrade", "Serbia", "Europe", "1690"],
            ["Lagos", "Nigeria", "Africa", "15400"],
            ["Lima", "Peru", "South America", "10900"],
            ["Paris", "France", "Europe", "11100"],
            ["Cairo", "Egypt", "Africa", "21300"],
            ["Toronto", "Canada", "North America", "6300"],
        ])
        .column_type(3, ColumnType::Number)
        .column_format(3, CellFormat::number(0))
        .column_align(3, Align::End)
        .value_filter(2, Condition::OneOf(vec!["Europe".into(), "Asia".into()]))
        .width(Sizing::Fixed(480.0))
        .height(Sizing::Fixed(240.0));
    let clear = Button::new("Clear filters");
    let t = table.clone();
    clear.on_click(move |_| t.clear_value_filters());
    list.add(&table);
    list.add(&clear);
    panel.add_at(&list, 16.0, 16.0);

    r##"// Right-click a column title: sort, filter by value (a funnel marks
// filtered columns), group by it, fit, freeze or hide it, or pick the
// columns shown. Continent starts filtered to Europe and Asia.
let list = Stack::vertical();
let table = Table::new(["City", "Country", "Continent", "Population (k)"])
    .rows([
        ["Tokyo", "Japan", "Asia", "37400"],
        ["Delhi", "India", "Asia", "31200"],
        ["Belgrade", "Serbia", "Europe", "1690"],
        ["Lagos", "Nigeria", "Africa", "15400"],
        ["Lima", "Peru", "South America", "10900"],
        ["Paris", "France", "Europe", "11100"],
        ["Cairo", "Egypt", "Africa", "21300"],
        ["Toronto", "Canada", "North America", "6300"],
    ])
    .column_type(3, ColumnType::Number)
    .column_format(3, CellFormat::number(0))
    .column_align(3, Align::End)
    .value_filter(2, Condition::OneOf(vec!["Europe".into(), "Asia".into()]))
    .width(Sizing::Fixed(480.0))
    .height(Sizing::Fixed(240.0));
let clear = Button::new("Clear filters");
let t = table.clone();
clear.on_click(move |_| t.clear_value_filters());
list.add(&table);
list.add(&clear);
panel.add_at(&list, 16.0, 16.0);"##
}

fn grid_spreadsheet(panel: &Panel) -> &'static str {
    // Select cells (Shift+click or Shift+arrows for a block), then Ctrl+C,
    // Ctrl+X and Ctrl+V copy, cut and paste blocks, Delete clears them,
    // Ctrl+Z and Ctrl+Y undo and redo. Ctrl+Enter while editing fills the
    // whole selection.
    let list = Stack::vertical();
    let table = Table::new(["A", "B", "C", "D"])
        .rows((1..=12).map(|i| [i.to_string(), (i * 2).to_string(), (i * i).to_string(), String::new()]))
        .selection_unit(SelectionUnit::Cell)
        .editable(true)
        .grid_lines(GridLines::Both)
        .row_numbers(true)
        .column_aggregate(0, Aggregate::Sum)
        .column_aggregate(1, Aggregate::Sum)
        .column_aggregate(2, Aggregate::Sum)
        .width(Sizing::Fixed(440.0))
        .height(Sizing::Fixed(260.0));
    let buttons = Stack::horizontal();
    let undo = Button::new("Undo");
    let t = table.clone();
    undo.on_click(move |_| {
        t.undo();
    });
    let redo = Button::new("Redo");
    let t = table.clone();
    redo.on_click(move |_| {
        t.redo();
    });
    let down = Button::new("Fill down");
    let t = table.clone();
    down.on_click(move |_| {
        t.fill_down();
    });
    let right = Button::new("Fill right");
    let t = table.clone();
    right.on_click(move |_| {
        t.fill_right();
    });
    buttons.add(&undo);
    buttons.add(&redo);
    buttons.add(&down);
    buttons.add(&right);
    list.add(&buttons);
    list.add(&table);
    panel.add_at(&list, 16.0, 16.0);

    r##"// Select cells (Shift+click or Shift+arrows for a block), then Ctrl+C,
// Ctrl+X and Ctrl+V copy, cut and paste blocks, Delete clears them,
// Ctrl+Z and Ctrl+Y undo and redo. Ctrl+Enter while editing fills the
// whole selection.
let list = Stack::vertical();
let table = Table::new(["A", "B", "C", "D"])
    .rows((1..=12).map(|i| [i.to_string(), (i * 2).to_string(), (i * i).to_string(), String::new()]))
    .selection_unit(SelectionUnit::Cell)
    .editable(true)
    .grid_lines(GridLines::Both)
    .row_numbers(true)
    .column_aggregate(0, Aggregate::Sum)
    .column_aggregate(1, Aggregate::Sum)
    .column_aggregate(2, Aggregate::Sum)
    .width(Sizing::Fixed(440.0))
    .height(Sizing::Fixed(260.0));
let buttons = Stack::horizontal();
let undo = Button::new("Undo");
let t = table.clone();
undo.on_click(move |_| {
    t.undo();
});
let redo = Button::new("Redo");
let t = table.clone();
redo.on_click(move |_| {
    t.redo();
});
let down = Button::new("Fill down");
let t = table.clone();
down.on_click(move |_| {
    t.fill_down();
});
let right = Button::new("Fill right");
let t = table.clone();
right.on_click(move |_| {
    t.fill_right();
});
buttons.add(&undo);
buttons.add(&redo);
buttons.add(&down);
buttons.add(&right);
list.add(&buttons);
list.add(&table);
panel.add_at(&list, 16.0, 16.0);"##
}

fn grid_find(panel: &Panel) -> &'static str {
    // Matches are highlighted without hiding any rows; Previous and Next
    // step through them, selecting each.
    let list = Stack::vertical();
    let bar = Stack::horizontal();
    let search = TextBox::new().placeholder("Find").width(180.0);
    let count = Label::new("");
    let table = Table::new(["Title", "Author", "Year"])
        .rows([
            ["The Left Hand of Darkness", "Ursula K. Le Guin", "1969"],
            ["Dune", "Frank Herbert", "1965"],
            ["The Dispossessed", "Ursula K. Le Guin", "1974"],
            ["Hyperion", "Dan Simmons", "1989"],
            ["The Fall of Hyperion", "Dan Simmons", "1990"],
            ["Neuromancer", "William Gibson", "1984"],
        ])
        .selection_unit(SelectionUnit::Cell)
        .width(Sizing::Fixed(460.0))
        .height(Sizing::Fixed(200.0));
    let (t, c) = (table.clone(), count.clone());
    search.on_change(move |b| {
        t.set_find(b.text());
        c.set_text(format!("{} matches", t.find_matches().len()));
    });
    let prev = Button::new("Previous");
    let t = table.clone();
    prev.on_click(move |_| {
        t.find_previous();
    });
    let next = Button::new("Next");
    let t = table.clone();
    next.on_click(move |_| {
        t.find_next();
    });
    bar.add(&search);
    bar.add(&prev);
    bar.add(&next);
    bar.add(&count);
    list.add(&bar);
    list.add(&table);
    panel.add_at(&list, 16.0, 16.0);

    r##"// Matches are highlighted without hiding any rows; Previous and Next
// step through them, selecting each.
let list = Stack::vertical();
let bar = Stack::horizontal();
let search = TextBox::new().placeholder("Find").width(180.0);
let count = Label::new("");
let table = Table::new(["Title", "Author", "Year"])
    .rows([
        ["The Left Hand of Darkness", "Ursula K. Le Guin", "1969"],
        ["Dune", "Frank Herbert", "1965"],
        ["The Dispossessed", "Ursula K. Le Guin", "1974"],
        ["Hyperion", "Dan Simmons", "1989"],
        ["The Fall of Hyperion", "Dan Simmons", "1990"],
        ["Neuromancer", "William Gibson", "1984"],
    ])
    .selection_unit(SelectionUnit::Cell)
    .width(Sizing::Fixed(460.0))
    .height(Sizing::Fixed(200.0));
let (t, c) = (table.clone(), count.clone());
search.on_change(move |b| {
    t.set_find(b.text());
    c.set_text(format!("{} matches", t.find_matches().len()));
});
let prev = Button::new("Previous");
let t = table.clone();
prev.on_click(move |_| {
    t.find_previous();
});
let next = Button::new("Next");
let t = table.clone();
next.on_click(move |_| {
    t.find_next();
});
bar.add(&search);
bar.add(&prev);
bar.add(&next);
bar.add(&count);
list.add(&bar);
list.add(&table);
panel.add_at(&list, 16.0, 16.0);"##
}

fn grid_cell_kinds(panel: &Panel) -> &'static str {
    // Badges (one color per value), sparklines from lists of numbers,
    // star ratings and progress bars.
    let table = Table::new(["Service", "Status", "Last 7 days", "Rating", "Load"])
        .rows([
            ["api", "Healthy", "12 14 13 18 22 19 25", "5", "72"],
            ["auth", "Degraded", "30 28 25 26 20 14 9", "3", "91"],
            ["billing", "Healthy", "5 6 5 7 6 8 7", "4", "35"],
            ["search", "Down", "18 17 0 0 3 9 15", "2", "8"],
            ["mail", "Healthy", "9 9 10 9 11 10 12", "4", "54"],
        ])
        .column_kind(1, CellKind::Badge)
        .column_kind(2, CellKind::Sparkline)
        .column_kind(3, CellKind::Rating)
        .column_kind(4, CellKind::Progress)
        .column_width(1, 110.0)
        .column_width(2, 140.0)
        .column_width(3, 110.0)
        .column_width(4, 100.0)
        .row_height(32.0)
        .width(Sizing::Fixed(560.0))
        .height(Sizing::Fixed(220.0));
    panel.add_at(&table, 16.0, 16.0);

    r##"// Badges (one color per value), sparklines from lists of numbers,
// star ratings and progress bars.
let table = Table::new(["Service", "Status", "Last 7 days", "Rating", "Load"])
    .rows([
        ["api", "Healthy", "12 14 13 18 22 19 25", "5", "72"],
        ["auth", "Degraded", "30 28 25 26 20 14 9", "3", "91"],
        ["billing", "Healthy", "5 6 5 7 6 8 7", "4", "35"],
        ["search", "Down", "18 17 0 0 3 9 15", "2", "8"],
        ["mail", "Healthy", "9 9 10 9 11 10 12", "4", "54"],
    ])
    .column_kind(1, CellKind::Badge)
    .column_kind(2, CellKind::Sparkline)
    .column_kind(3, CellKind::Rating)
    .column_kind(4, CellKind::Progress)
    .column_width(1, 110.0)
    .column_width(2, 140.0)
    .column_width(3, 110.0)
    .column_width(4, 100.0)
    .row_height(32.0)
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(220.0));
panel.add_at(&table, 16.0, 16.0);"##
}

fn grid_row_actions(panel: &Panel) -> &'static str {
    // Hover a row for its buttons: copy it, or remove it. Alt+Up and
    // Alt+Down move the selected row (dragging works too).
    let list = Stack::vertical();
    let status = Label::new("Hover a row");
    let table = Table::new(["Task", "Owner", "Due"])
        .rows([
            ["Write the spec", "Ana", "2025-02-03"],
            ["Review designs", "Marko", "2025-02-05"],
            ["Fix login bug", "Ivan", "2025-02-06"],
            ["Release 1.2", "Ana", "2025-02-10"],
            ["Plan the offsite", "Marko", "2025-02-14"],
        ])
        .row_actions([Icon::Copy, Icon::Close])
        .row_reorder(true)
        .column_format(2, CellFormat::date("MMM D"))
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(200.0));
    let s = status.clone();
    table.on_row_action(move |t, row, action| {
        let name = t.cell(row, 0).unwrap_or_default();
        if action == 0 {
            clipboard::set(t.row(row).unwrap_or_default().join("\t"));
            s.set_text(format!("Copied \"{name}\""));
        } else {
            let rows: Vec<Vec<String>> = (0..t.row_count()).filter(|&r| r != row).filter_map(|r| t.row(r)).collect();
            t.set_rows(rows);
            s.set_text(format!("Removed \"{name}\""));
        }
    });
    list.add(&table);
    list.add(&status);
    panel.add_at(&list, 16.0, 16.0);

    r##"// Hover a row for its buttons: copy it, or remove it. Alt+Up and
// Alt+Down move the selected row (dragging works too).
let list = Stack::vertical();
let status = Label::new("Hover a row");
let table = Table::new(["Task", "Owner", "Due"])
    .rows([
        ["Write the spec", "Ana", "2025-02-03"],
        ["Review designs", "Marko", "2025-02-05"],
        ["Fix login bug", "Ivan", "2025-02-06"],
        ["Release 1.2", "Ana", "2025-02-10"],
        ["Plan the offsite", "Marko", "2025-02-14"],
    ])
    .row_actions([Icon::Copy, Icon::Close])
    .row_reorder(true)
    .column_format(2, CellFormat::date("MMM D"))
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(200.0));
let s = status.clone();
table.on_row_action(move |t, row, action| {
    let name = t.cell(row, 0).unwrap_or_default();
    if action == 0 {
        clipboard::set(t.row(row).unwrap_or_default().join("\t"));
        s.set_text(format!("Copied \"{name}\""));
    } else {
        let rows: Vec<Vec<String>> = (0..t.row_count()).filter(|&r| r != row).filter_map(|r| t.row(r)).collect();
        t.set_rows(rows);
        s.set_text(format!("Removed \"{name}\""));
    }
});
list.add(&table);
list.add(&status);
panel.add_at(&list, 16.0, 16.0);"##
}

fn grid_export(panel: &Panel) -> &'static str {
    // Exports take the shown columns in their order and the shown rows;
    // the selection exports take only what is selected. Values are written
    // as shown here (export_formatted).
    let list = Stack::vertical();
    let output = TextArea::new().read_only(true).rows(7).width(460.0);
    let table = Table::new(["Name", "Role", "Salary"])
        .rows([
            ["Ana", "Engineer", "72000"],
            ["Bo", "Designer", "64000"],
            ["Cy", "Manager", "88000"],
            ["Di", "Engineer", "69000"],
        ])
        .selection_mode(SelectionMode::Multiple)
        .column_format(2, CellFormat::currency("$", 0))
        .column_align(2, Align::End)
        .export_formatted(true)
        .width(Sizing::Fixed(460.0))
        .height(Sizing::Fixed(150.0));
    table.set_selected_rows([0, 3]);
    let buttons = Stack::horizontal();
    let csv = Button::new("Selection as CSV");
    let (t, o) = (table.clone(), output.clone());
    csv.on_click(move |_| o.set_text(t.selection_to_csv()));
    let md = Button::new("Table as Markdown");
    let (t, o) = (table.clone(), output.clone());
    md.on_click(move |_| o.set_text(t.to_markdown()));
    buttons.add(&csv);
    buttons.add(&md);
    list.add(&table);
    list.add(&buttons);
    list.add(&output);
    panel.add_at(&list, 16.0, 16.0);

    r##"// Exports take the shown columns in their order and the shown rows;
// the selection exports take only what is selected. Values are written
// as shown here (export_formatted).
let list = Stack::vertical();
let output = TextArea::new().read_only(true).rows(7).width(460.0);
let table = Table::new(["Name", "Role", "Salary"])
    .rows([
        ["Ana", "Engineer", "72000"],
        ["Bo", "Designer", "64000"],
        ["Cy", "Manager", "88000"],
        ["Di", "Engineer", "69000"],
    ])
    .selection_mode(SelectionMode::Multiple)
    .column_format(2, CellFormat::currency("$", 0))
    .column_align(2, Align::End)
    .export_formatted(true)
    .width(Sizing::Fixed(460.0))
    .height(Sizing::Fixed(150.0));
table.set_selected_rows([0, 3]);
let buttons = Stack::horizontal();
let csv = Button::new("Selection as CSV");
let (t, o) = (table.clone(), output.clone());
csv.on_click(move |_| o.set_text(t.selection_to_csv()));
let md = Button::new("Table as Markdown");
let (t, o) = (table.clone(), output.clone());
md.on_click(move |_| o.set_text(t.to_markdown()));
buttons.add(&csv);
buttons.add(&md);
list.add(&table);
list.add(&buttons);
list.add(&output);
panel.add_at(&list, 16.0, 16.0);"##
}
