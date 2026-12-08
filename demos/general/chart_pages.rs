//! The examples under "Charts" in the menu: one entry per chart kind,
//! each with a few variants.

use limitless_ui::prelude::*;

use super::Variant;

/// The menu entries: title, icon and variants.
pub const CHART_PAGES: &[(&str, Icon, &[Variant])] = &[
    ("Area Chart", Icon::AreaChart, AREA),
    ("Bar Chart", Icon::Chart, BARS),
    ("Bar List", Icon::BarList, BAR_LIST),
    ("Bar Segment", Icon::BarSegment, BAR_SEGMENT),
    ("Donut Chart", Icon::DonutChart, DONUT),
    ("Line Chart", Icon::LineChart, LINES),
    ("Pie Chart", Icon::PieChart, PIE),
    ("Radar Chart", Icon::RadarChart, RADAR),
    ("Scatter Chart", Icon::ScatterChart, SCATTER),
    ("Sparkline", Icon::Sparkline, SPARKLINE),
];

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Every axis chart example is this size.
fn chart() -> Chart {
    Chart::new().width(Sizing::Fixed(560.0)).height(Sizing::Fixed(300.0))
}

// ---------------------------------------------------------------- Area

const AREA: &[Variant] = &[("Basic", area_basic), ("Stacked", area_stacked), ("Curved", area_curved)];

fn area_basic(panel: &Panel) -> &'static str {
    let chart = chart()
        .labels(MONTHS)
        .series(Series::area("Revenue", [32.0, 38.0, 35.0, 44.0, 52.0, 49.0, 61.0, 66.0, 58.0, 70.0, 77.0, 84.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// The area under the line fades towards zero.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Jan", "Feb", "Mar", /* ... */ "Dec"])
    .series(Series::area("Revenue", [32.0, 38.0, 35.0, /* ... */ 84.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn area_stacked(panel: &Panel) -> &'static str {
    let chart = chart()
        .labels(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"])
        .series(Series::stacked_area("Desktop", [40.0, 44.0, 42.0, 50.0, 47.0, 30.0, 26.0]))
        .series(Series::stacked_area("Mobile", [28.0, 30.0, 35.0, 33.0, 38.0, 45.0, 48.0]))
        .series(Series::stacked_area("Tablet", [8.0, 9.0, 7.0, 10.0, 12.0, 15.0, 14.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Stacked areas pile up in the order they were added.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"])
    .series(Series::stacked_area("Desktop", [40.0, 44.0, 42.0, 50.0, 47.0, 30.0, 26.0]))
    .series(Series::stacked_area("Mobile", [28.0, 30.0, 35.0, 33.0, 38.0, 45.0, 48.0]))
    .series(Series::stacked_area("Tablet", [8.0, 9.0, 7.0, 10.0, 12.0, 15.0, 14.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn area_curved(panel: &Panel) -> &'static str {
    let chart = chart()
        .curved(true)
        .labels(MONTHS)
        .series(Series::area("This year", [20.0, 26.0, 41.0, 38.0, 52.0, 47.0, 58.0, 71.0, 64.0, 69.0, 80.0, 76.0]))
        .series(Series::area("Last year", [18.0, 21.0, 25.0, 30.0, 28.0, 35.0, 39.0, 44.0, 41.0, 46.0, 50.0, 55.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Smooth curves that never overshoot the values.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .curved(true)
    .labels(["Jan", "Feb", "Mar", /* ... */ "Dec"])
    .series(Series::area("This year", [20.0, 26.0, 41.0, /* ... */ 76.0]))
    .series(Series::area("Last year", [18.0, 21.0, 25.0, /* ... */ 55.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Bars

const BARS: &[Variant] = &[
    ("Grouped", bars_grouped),
    ("Stacked", bars_stacked),
    ("With Line", bars_with_line),
    ("Candles", bars_candles),
];

fn bars_grouped(panel: &Panel) -> &'static str {
    let chart = chart()
        .labels(["Q1", "Q2", "Q3", "Q4"])
        .series(Series::bars("2025", [120.0, 135.0, 128.0, 160.0]))
        .series(Series::bars("2026", [140.0, 150.0, 171.0, 185.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Several bar series stand side by side.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Q1", "Q2", "Q3", "Q4"])
    .series(Series::bars("2025", [120.0, 135.0, 128.0, 160.0]))
    .series(Series::bars("2026", [140.0, 150.0, 171.0, 185.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn bars_stacked(panel: &Panel) -> &'static str {
    let chart = chart()
        .labels(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"])
        .series(Series::stacked_bars("Web", [30.0, 34.0, 29.0, 41.0, 45.0, 22.0, 18.0]))
        .series(Series::stacked_bars("Mobile", [22.0, 25.0, 28.0, 24.0, 30.0, 38.0, 35.0]))
        .series(Series::stacked_bars("Refunds", [-4.0, -2.0, -5.0, -3.0, -6.0, -2.0, -1.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Stacked series pile up: positive values upwards, negative downwards.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"])
    .series(Series::stacked_bars("Web", [30.0, 34.0, 29.0, 41.0, 45.0, 22.0, 18.0]))
    .series(Series::stacked_bars("Mobile", [22.0, 25.0, 28.0, 24.0, 30.0, 38.0, 35.0]))
    .series(Series::stacked_bars("Refunds", [-4.0, -2.0, -5.0, -3.0, -6.0, -2.0, -1.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn bars_with_line(panel: &Panel) -> &'static str {
    let chart = chart()
        .labels(MONTHS)
        .series(Series::bars("Sales", [12.0, 15.0, 11.0, 18.0, 21.0, 19.0, 24.0, 26.0, 22.0, 27.0, 31.0, 35.0]))
        .series(Series::line("Target", [14.0, 15.0, 16.0, 17.0, 18.0, 19.0, 20.0, 22.0, 24.0, 26.0, 28.0, 30.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Kinds mix freely on one value axis.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Jan", "Feb", "Mar", /* ... */ "Dec"])
    .series(Series::bars("Sales", [12.0, 15.0, 11.0, /* ... */ 35.0]))
    .series(Series::line("Target", [14.0, 15.0, 16.0, /* ... */ 30.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

/// A made-up but repeatable price history.
fn prices() -> Vec<Candle> {
    let mut price = 100.0;
    (0..40)
        .map(|i| {
            let t = i as f32;
            let open = price;
            let close = open + (t * 1.7).sin() * 4.0 + 0.4;
            let high = open.max(close) + 0.5 + (t * 0.9).cos().abs() * 2.0;
            let low = open.min(close) - 0.5 - (t * 1.3).sin().abs() * 2.0;
            price = close;
            Candle::new(open, high, low, close)
        })
        .collect()
}

fn bars_candles(panel: &Panel) -> &'static str {
    let candles = prices();
    // 5-step moving average of the closes.
    let average: Vec<f32> = (0..candles.len())
        .map(|i| {
            let window = &candles[i.saturating_sub(4)..=i];
            window.iter().map(|c| c.close).sum::<f32>() / window.len() as f32
        })
        .collect();
    let chart = chart()
        .series(Series::candles("ACME", candles))
        .series(Series::line("Average (5)", average).color(Color::rgb(0xF2A33A)));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Candlesticks (open, high, low, close), with a moving average.
let mut price = 100.0;
let candles: Vec<Candle> = (0..40)
    .map(|i| {
        let t = i as f32;
        let open = price;
        let close = open + (t * 1.7).sin() * 4.0 + 0.4;
        let high = open.max(close) + 0.5 + (t * 0.9).cos().abs() * 2.0;
        let low = open.min(close) - 0.5 - (t * 1.3).sin().abs() * 2.0;
        price = close;
        Candle::new(open, high, low, close)
    })
    .collect();
let average: Vec<f32> = (0..candles.len())
    .map(|i| {
        let window = &candles[i.saturating_sub(4)..=i];
        window.iter().map(|c| c.close).sum::<f32>() / window.len() as f32
    })
    .collect();
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .series(Series::candles("ACME", candles))
    .series(Series::line("Average (5)", average).color(Color::rgb(0xF2A33A)));
panel.add_at(&chart, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Bar list

const BAR_LIST: &[Variant] = &[("Basic", bar_list_basic), ("Custom", bar_list_custom)];

fn bar_list_basic(panel: &Panel) -> &'static str {
    let list = BarList::new()
        .width(Sizing::Fixed(420.0))
        .item("/home", 843.0)
        .item("/imprint", 46.0)
        .item("/cancellation", 3.0)
        .item("/blocks", 108.0)
        .item("/documentation", 384.0);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Sorted from largest to smallest.
let list = BarList::new()
    .width(Sizing::Fixed(420.0))
    .item("/home", 843.0)
    .item("/imprint", 46.0)
    .item("/cancellation", 3.0)
    .item("/blocks", 108.0)
    .item("/documentation", 384.0);
panel.add_at(&list, 16.0, 16.0);"#
}

fn bar_list_custom(panel: &Panel) -> &'static str {
    let list = BarList::new()
        .width(Sizing::Fixed(420.0))
        .sort(false)
        .format(|v| format!("${v:.0}"))
        .item_colored("Rent", 1450.0, Color::rgb(0xE0457B))
        .item_colored("Groceries", 620.0, Color::rgb(0x3FB68B))
        .item_colored("Transport", 210.0, Color::rgb(0xF2A33A))
        .item_colored("Fun", 340.0, Color::rgb(0x9B6BF2));
    panel.add_at(&list, 16.0, 16.0);

    r#"// In the order added, with own colors and value format.
let list = BarList::new()
    .width(Sizing::Fixed(420.0))
    .sort(false)
    .format(|v| format!("${v:.0}"))
    .item_colored("Rent", 1450.0, Color::rgb(0xE0457B))
    .item_colored("Groceries", 620.0, Color::rgb(0x3FB68B))
    .item_colored("Transport", 210.0, Color::rgb(0xF2A33A))
    .item_colored("Fun", 340.0, Color::rgb(0x9B6BF2));
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Bar segment

const BAR_SEGMENT: &[Variant] = &[("Basic", segment_basic), ("Marker", segment_marker), ("Storage", segment_storage)];

fn segment_basic(panel: &Panel) -> &'static str {
    let bar = BarSegment::new()
        .width(Sizing::Fixed(420.0))
        .segment("Direct", 420.0)
        .segment("Search", 310.0)
        .segment("Social", 120.0)
        .segment("Email", 60.0);
    panel.add_at(&bar, 16.0, 24.0);

    r#"// Hover a part for its value.
let bar = BarSegment::new()
    .width(Sizing::Fixed(420.0))
    .segment("Direct", 420.0)
    .segment("Search", 310.0)
    .segment("Social", 120.0)
    .segment("Email", 60.0);
panel.add_at(&bar, 16.0, 24.0);"#
}

fn segment_marker(panel: &Panel) -> &'static str {
    let bar = BarSegment::new()
        .width(Sizing::Fixed(420.0))
        .thickness(14.0)
        .marker(Some(0.62))
        .segment_colored("Poor", 40.0, Color::rgb(0xE0566B))
        .segment_colored("Fair", 30.0, Color::rgb(0xF2A33A))
        .segment_colored("Good", 30.0, Color::rgb(0x3FB68B));
    panel.add_at(&bar, 16.0, 24.0);

    r#"// A pointer above the bar, e.g. a current score.
let bar = BarSegment::new()
    .width(Sizing::Fixed(420.0))
    .thickness(14.0)
    .marker(Some(0.62)) // 62% along
    .segment_colored("Poor", 40.0, Color::rgb(0xE0566B))
    .segment_colored("Fair", 30.0, Color::rgb(0xF2A33A))
    .segment_colored("Good", 30.0, Color::rgb(0x3FB68B));
panel.add_at(&bar, 16.0, 24.0);"#
}

fn segment_storage(panel: &Panel) -> &'static str {
    let bar = BarSegment::new()
        .width(Sizing::Fixed(420.0))
        .thickness(20.0)
        .format(|v| format!("{v:.0} GB"))
        .segment("Apps", 92.0)
        .segment("Photos", 140.0)
        .segment("Documents", 38.0)
        .segment("System", 24.0)
        .segment_colored("Free", 218.0, Color::rgb(0x3A3D46));
    panel.add_at(&bar, 16.0, 24.0);

    r#"// A disk: thicker bar, values in GB, free space in a quiet gray.
let bar = BarSegment::new()
    .width(Sizing::Fixed(420.0))
    .thickness(20.0)
    .format(|v| format!("{v:.0} GB"))
    .segment("Apps", 92.0)
    .segment("Photos", 140.0)
    .segment("Documents", 38.0)
    .segment("System", 24.0)
    .segment_colored("Free", 218.0, Color::rgb(0x3A3D46));
panel.add_at(&bar, 16.0, 24.0);"#
}

// ---------------------------------------------------------------- Donut

const DONUT: &[Variant] = &[("Basic", donut_basic), ("Thin", donut_thin)];

fn donut_basic(panel: &Panel) -> &'static str {
    let donut = PieChart::donut()
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(240.0))
        .slice("New York", 980.0)
        .slice("London", 456.0)
        .slice("Hong Kong", 390.0)
        .slice("San Francisco", 240.0)
        .slice("Singapore", 190.0);
    panel.add_at(&donut, 16.0, 16.0);

    r#"// The hole shows the total, or the slice under the pointer.
let donut = PieChart::donut()
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(240.0))
    .slice("New York", 980.0)
    .slice("London", 456.0)
    .slice("Hong Kong", 390.0)
    .slice("San Francisco", 240.0)
    .slice("Singapore", 190.0);
panel.add_at(&donut, 16.0, 16.0);"#
}

fn donut_thin(panel: &Panel) -> &'static str {
    let donut = PieChart::new()
        .hole(0.78)
        .gap(4.0)
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(240.0))
        .center_label("Spent")
        .format(|v| format!("${v:.0}"))
        .slice("Rent", 1450.0)
        .slice("Food", 620.0)
        .slice("Travel", 340.0)
        .slice("Other", 210.0);
    panel.add_at(&donut, 16.0, 16.0);

    r#"// A thin ring with wide gaps, money values and an own label.
let donut = PieChart::new()
    .hole(0.78)
    .gap(4.0)
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(240.0))
    .center_label("Spent")
    .format(|v| format!("${v:.0}"))
    .slice("Rent", 1450.0)
    .slice("Food", 620.0)
    .slice("Travel", 340.0)
    .slice("Other", 210.0);
panel.add_at(&donut, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Lines

const LINES: &[Variant] = &[("Basic", lines_basic), ("Curved", lines_curved), ("Gaps", lines_gaps)];

fn lines_basic(panel: &Panel) -> &'static str {
    let chart = chart()
        .labels(MONTHS)
        .series(Series::line("Visitors", [42.0, 48.0, 51.0, 47.0, 60.0, 72.0, 80.0, 77.0, 69.0, 64.0, 58.0, 66.0]))
        .series(Series::line("Signups", [12.0, 15.0, 14.0, 18.0, 22.0, 30.0, 34.0, 31.0, 27.0, 25.0, 21.0, 26.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Jan", "Feb", "Mar", /* ... */ "Dec"])
    .series(Series::line("Visitors", [42.0, 48.0, 51.0, /* ... */ 66.0]))
    .series(Series::line("Signups", [12.0, 15.0, 14.0, /* ... */ 26.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn lines_curved(panel: &Panel) -> &'static str {
    let chart = chart()
        .curved(true)
        .labels(MONTHS)
        .series(Series::line("Temperature", [2.0, 4.0, 9.0, 14.0, 19.0, 23.0, 26.0, 25.0, 20.0, 14.0, 8.0, 3.0]))
        .series(Series::line("Rain (cm)", [5.0, 4.0, 5.0, 6.0, 7.0, 8.0, 6.0, 7.0, 6.0, 7.0, 7.0, 6.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .curved(true)
    .labels(["Jan", "Feb", "Mar", /* ... */ "Dec"])
    .series(Series::line("Temperature", [2.0, 4.0, 9.0, /* ... */ 3.0]))
    .series(Series::line("Rain (cm)", [5.0, 4.0, 5.0, /* ... */ 6.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn lines_gaps(panel: &Panel) -> &'static str {
    let nan = f32::NAN;
    let chart = chart()
        .labels(MONTHS)
        .series(Series::line("Sensor", [7.0, 8.0, 7.5, nan, nan, 9.0, 10.5, 10.0, nan, 8.0, 7.0, 7.5]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Missing values (NAN) leave a gap in the line.
let nan = f32::NAN;
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Jan", "Feb", "Mar", /* ... */ "Dec"])
    .series(Series::line("Sensor", [7.0, 8.0, 7.5, nan, nan, 9.0, 10.5, 10.0, nan, 8.0, 7.0, 7.5]));
panel.add_at(&chart, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Pie

const PIE: &[Variant] = &[("Basic", pie_basic), ("Colored", pie_colored)];

fn pie_basic(panel: &Panel) -> &'static str {
    let pie = PieChart::new()
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(240.0))
        .slice("Chrome", 64.0)
        .slice("Safari", 19.0)
        .slice("Edge", 5.0)
        .slice("Firefox", 3.0)
        .slice("Other", 9.0);
    panel.add_at(&pie, 16.0, 16.0);

    r#"// Slices start at the top and go clockwise. Hover one for its value.
let pie = PieChart::new()
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(240.0))
    .slice("Chrome", 64.0)
    .slice("Safari", 19.0)
    .slice("Edge", 5.0)
    .slice("Firefox", 3.0)
    .slice("Other", 9.0);
panel.add_at(&pie, 16.0, 16.0);"#
}

fn pie_colored(panel: &Panel) -> &'static str {
    let pie = PieChart::new()
        .gap(0.0)
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(240.0))
        .format(|v| format!("{v:.0} votes"))
        .slice_colored("Yes", 412.0, Color::rgb(0x3FB68B))
        .slice_colored("No", 268.0, Color::rgb(0xE0566B))
        .slice_colored("Abstain", 61.0, Color::rgb(0x8A93A6));
    panel.add_at(&pie, 16.0, 16.0);

    r#"// Own colors, no gaps, and a value format.
let pie = PieChart::new()
    .gap(0.0)
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(240.0))
    .format(|v| format!("{v:.0} votes"))
    .slice_colored("Yes", 412.0, Color::rgb(0x3FB68B))
    .slice_colored("No", 268.0, Color::rgb(0xE0566B))
    .slice_colored("Abstain", 61.0, Color::rgb(0x8A93A6));
panel.add_at(&pie, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Radar

const RADAR: &[Variant] = &[("Filled", radar_filled), ("Outline", radar_outline)];

fn radar_filled(panel: &Panel) -> &'static str {
    let radar = RadarChart::new()
        .width(Sizing::Fixed(440.0))
        .height(Sizing::Fixed(320.0))
        .axes(["Speed", "Power", "Range", "Comfort", "Safety", "Price"])
        .series(Series::area("Model A", [8.0, 6.0, 7.0, 5.0, 7.0, 4.0]))
        .series(Series::area("Model B", [5.0, 8.0, 6.0, 8.0, 6.0, 7.0]));
    panel.add_at(&radar, 16.0, 16.0);

    r#"// Area series are filled. Hover near a spoke for its values.
let radar = RadarChart::new()
    .width(Sizing::Fixed(440.0))
    .height(Sizing::Fixed(320.0))
    .axes(["Speed", "Power", "Range", "Comfort", "Safety", "Price"])
    .series(Series::area("Model A", [8.0, 6.0, 7.0, 5.0, 7.0, 4.0]))
    .series(Series::area("Model B", [5.0, 8.0, 6.0, 8.0, 6.0, 7.0]));
panel.add_at(&radar, 16.0, 16.0);"#
}

fn radar_outline(panel: &Panel) -> &'static str {
    let radar = RadarChart::new()
        .width(Sizing::Fixed(440.0))
        .height(Sizing::Fixed(320.0))
        .max(Some(100.0))
        .axes(["Rust", "Go", "Python", "TypeScript", "C++"])
        .series(Series::line("Team 1", [90.0, 40.0, 70.0, 55.0, 60.0]))
        .series(Series::line("Team 2", [50.0, 85.0, 60.0, 80.0, 30.0]))
        .series(Series::line("Team 3", [30.0, 50.0, 95.0, 40.0, 75.0]));
    panel.add_at(&radar, 16.0, 16.0);

    r#"// Line series are only outlined. The scale is fixed to 0-100.
let radar = RadarChart::new()
    .width(Sizing::Fixed(440.0))
    .height(Sizing::Fixed(320.0))
    .max(Some(100.0))
    .axes(["Rust", "Go", "Python", "TypeScript", "C++"])
    .series(Series::line("Team 1", [90.0, 40.0, 70.0, 55.0, 60.0]))
    .series(Series::line("Team 2", [50.0, 85.0, 60.0, 80.0, 30.0]))
    .series(Series::line("Team 3", [30.0, 50.0, 95.0, 40.0, 75.0]));
panel.add_at(&radar, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Scatter

const SCATTER: &[Variant] = &[("Basic", scatter_basic), ("Bubbles", scatter_bubbles)];

/// Repeatable made-up points around a rising trend.
fn cloud(n: usize, seed: f32, x0: f32, slope: f32) -> Vec<(f32, f32)> {
    (0..n)
        .map(|i| {
            let t = i as f32 + seed;
            let x = x0 + (t * 7.13).sin().abs() * 30.0;
            let y = (x - x0) * slope + 50.0 + (t * 3.7).cos() * 8.0;
            (x, y)
        })
        .collect()
}

fn scatter_basic(panel: &Panel) -> &'static str {
    let chart = ScatterChart::new()
        .width(Sizing::Fixed(560.0))
        .height(Sizing::Fixed(320.0))
        .x_title("Height (cm)")
        .y_title("Weight (kg)")
        .series(ScatterSeries::new("Group A", cloud(30, 0.0, 155.0, 0.8)))
        .series(ScatterSeries::new("Group B", cloud(30, 50.0, 165.0, 1.0)));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Both axes are numeric and fitted to the data.
let chart = ScatterChart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(320.0))
    .x_title("Height (cm)")
    .y_title("Weight (kg)")
    .series(ScatterSeries::new("Group A", [(158.2, 52.0), (171.0, 63.5), /* ... */]))
    .series(ScatterSeries::new("Group B", [(166.4, 61.0), (188.1, 79.2), /* ... */]));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn scatter_bubbles(panel: &Panel) -> &'static str {
    // Life expectancy against income, sized by population (millions).
    let countries = [
        (1.2, 63.0, 210.0), (4.5, 71.0, 1400.0), (12.0, 76.0, 1380.0), (9.0, 73.0, 270.0),
        (35.0, 81.0, 67.0), (48.0, 82.0, 83.0), (63.0, 79.0, 330.0), (2.4, 66.0, 115.0),
        (18.0, 77.0, 145.0), (40.0, 84.0, 125.0),
    ];
    let chart = ScatterChart::new()
        .width(Sizing::Fixed(560.0))
        .height(Sizing::Fixed(320.0))
        .x_title("Income ($k)")
        .y_title("Life expectancy")
        .legend(false)
        .series(
            ScatterSeries::new("Countries", countries.map(|(x, y, _)| (x, y)))
                .sizes(countries.map(|(_, _, s)| s)),
        );
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Sizes make it a bubble chart: bubble area follows the size.
let countries = [(1.2, 63.0, 210.0), (4.5, 71.0, 1400.0), /* ... */];
let chart = ScatterChart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(320.0))
    .x_title("Income ($k)")
    .y_title("Life expectancy")
    .legend(false)
    .series(
        ScatterSeries::new("Countries", countries.map(|(x, y, _)| (x, y)))
            .sizes(countries.map(|(_, _, s)| s)),
    );
panel.add_at(&chart, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Sparkline

const SPARKLINE: &[Variant] = &[("Kinds", sparkline_kinds), ("Tickers", sparkline_tickers)];

/// `label` in a box `width` wide, so rows line up.
fn fixed(label: Label, width: f32) -> Stack {
    let cell = Stack::horizontal().width(Sizing::Fixed(width));
    cell.add(&label);
    cell
}

const WAVE: [f32; 20] = [
    4.0, 6.0, 5.0, 8.0, 7.0, 9.0, 6.0, 7.0, 10.0, 12.0, 11.0, 9.0, 10.0, 13.0, 12.0, 15.0, 14.0, 13.0, 16.0, 18.0,
];

fn sparkline_kinds(panel: &Panel) -> &'static str {
    let rows = Stack::vertical().spacing(12.0);
    for (name, kind) in [("Line", SparkKind::Line), ("Area", SparkKind::Area), ("Bars", SparkKind::Bars)] {
        let row = Stack::horizontal().spacing(12.0).content_align(Align::Center);
        row.add(&fixed(Label::new(name), 60.0));
        row.add(&Sparkline::new(WAVE).kind(kind));
        row.add(&Sparkline::new(WAVE).kind(kind).curved(true).color(Color::rgb(0x3FB68B)));
        rows.add(&row);
    }
    panel.add_at(&rows, 16.0, 16.0);

    r#"// No axes or labels: just the shape. Fits a line of text.
let values = [4.0, 6.0, 5.0, 8.0, /* ... */ 18.0];
let line = Sparkline::new(values);
let area = Sparkline::new(values).kind(SparkKind::Area);
let bars = Sparkline::new(values).kind(SparkKind::Bars);
let curved = Sparkline::new(values).curved(true).color(Color::rgb(0x3FB68B));

// Live data: keep the last 60 values.
line.push(19.0, 60);"#
}

fn sparkline_tickers(panel: &Panel) -> &'static str {
    let rows = Stack::vertical().spacing(10.0);
    let tickers = [("ACME", 0.0, 0.6), ("GLOBX", 2.0, -0.4), ("INITECH", 5.0, 0.2), ("UMBRL", 9.0, -0.1)];
    for (name, seed, trend) in tickers {
        let values: Vec<f32> = (0..30)
            .map(|i| {
                let t = i as f32 + seed;
                100.0 + t * trend * 3.0 + (t * 0.9).sin() * 4.0 + (t * 2.3).cos() * 2.0
            })
            .collect();
        let (first, last) = (values[0], values[values.len() - 1]);
        let change = (last - first) / first * 100.0;
        let color = if change >= 0.0 { Color::rgb(0x3FB68B) } else { Color::rgb(0xE0566B) };
        let row = Stack::horizontal().spacing(16.0).content_align(Align::Center);
        row.add(&fixed(Label::new(name), 70.0));
        row.add(&Sparkline::new(values).kind(SparkKind::Area).color(color).width(Sizing::Fixed(140.0)));
        row.add(&fixed(Label::new(format!("{last:.2}")), 60.0));
        row.add(&Label::new(format!("{change:+.1}%")));
        rows.add(&row);
    }
    panel.add_at(&rows, 16.0, 16.0);

    r#"// Sparklines in rows, colored by the direction of the change.
for (name, values) in tickers {
    let change = (values[values.len() - 1] - values[0]) / values[0] * 100.0;
    let color = if change >= 0.0 { Color::rgb(0x3FB68B) } else { Color::rgb(0xE0566B) };
    let row = Stack::horizontal().spacing(16.0).content_align(Align::Center);
    row.add(&Label::new(name));
    row.add(&Sparkline::new(values).kind(SparkKind::Area).color(color).width(Sizing::Fixed(140.0)));
    row.add(&Label::new(format!("{change:+.1}%")));
    rows.add(&row);
}"#
}
