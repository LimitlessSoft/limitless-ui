//! The examples under "Charts" in the menu: one entry per chart kind,
//! each with a few variants.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use limitless_ui::prelude::*;

use super::Variant;

/// The menu entries: title, icon and variants.
pub const CHART_PAGES: &[(&str, Icon, &[Variant])] = &[
    ("Area Chart", Icon::AreaChart, AREA),
    ("Bar Chart", Icon::Chart, BARS),
    ("Bar List", Icon::BarList, BAR_LIST),
    ("Bar Segment", Icon::BarSegment, BAR_SEGMENT),
    ("Donut Chart", Icon::DonutChart, DONUT),
    ("Funnel Chart", Icon::Rows, FUNNEL),
    ("Gauge", Icon::Loader, GAUGE),
    ("Heatmap", Icon::Table, HEATMAP),
    ("Line Chart", Icon::LineChart, LINES),
    ("Live Chart", Icon::Sparkline, LIVE),
    ("Pie Chart", Icon::PieChart, PIE),
    ("Radar Chart", Icon::RadarChart, RADAR),
    ("Scatter Chart", Icon::ScatterChart, SCATTER),
    ("Sparkline", Icon::Sparkline, SPARKLINE),
];

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Every axis chart example is this size.
fn chart() -> Chart {
    Chart::new().width(Sizing::Fixed(560.0)).height(Sizing::Fixed(300.0))
}

// ---------------------------------------------------------------- Area

const AREA: &[Variant] =
    &[("Basic", area_basic), ("Stacked", area_stacked), ("Curved", area_curved), ("100% Stacked", area_percent)];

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
    ("Horizontal", bars_horizontal),
    ("Modes", bars_modes),
    ("Data Labels", bars_data_labels),
    ("Click", bars_click),
    ("Log Scale", bars_log),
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

const BAR_LIST: &[Variant] = &[("Basic", bar_list_basic), ("Custom", bar_list_custom), ("Top & Click", bar_list_top)];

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

const BAR_SEGMENT: &[Variant] = &[
    ("Basic", segment_basic),
    ("Marker", segment_marker),
    ("Storage", segment_storage),
    ("Labels & Click", segment_labels),
];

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

const DONUT: &[Variant] =
    &[("Basic", donut_basic), ("Thin", donut_thin), ("Center Text", donut_center), ("Half", donut_half)];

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

const LINES: &[Variant] = &[
    ("Basic", lines_basic),
    ("Curved", lines_curved),
    ("Gaps", lines_gaps),
    ("Styles", lines_styles),
    ("Dual Axis", lines_dual_axis),
    ("References", lines_references),
    ("Crosshair", lines_crosshair),
    ("Zoom & Pan", lines_zoom),
    ("Animated", lines_animated),
];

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

const PIE: &[Variant] = &[("Basic", pie_basic), ("Colored", pie_colored), ("Labels & Click", pie_labels)];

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

const RADAR: &[Variant] = &[("Filled", radar_filled), ("Outline", radar_outline), ("Circular", radar_circular)];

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

const SCATTER: &[Variant] = &[
    ("Basic", scatter_basic),
    ("Bubbles", scatter_bubbles),
    ("Trend Lines", scatter_trend),
    ("Log Axis & Click", scatter_log),
];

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
        (1.2, 63.0, 210.0),
        (4.5, 71.0, 1400.0),
        (12.0, 76.0, 1380.0),
        (9.0, 73.0, 270.0),
        (35.0, 81.0, 67.0),
        (48.0, 82.0, 83.0),
        (63.0, 79.0, 330.0),
        (2.4, 66.0, 115.0),
        (18.0, 77.0, 145.0),
        (40.0, 84.0, 125.0),
    ];
    let chart = ScatterChart::new()
        .width(Sizing::Fixed(560.0))
        .height(Sizing::Fixed(320.0))
        .x_title("Income ($k)")
        .y_title("Life expectancy")
        .legend(false)
        .series(ScatterSeries::new("Countries", countries.map(|(x, y, _)| (x, y))).sizes(countries.map(|(_, _, s)| s)));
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

const SPARKLINE: &[Variant] =
    &[("Kinds", sparkline_kinds), ("Tickers", sparkline_tickers), ("Extras", sparkline_extras)];

/// `label` in a box `width` wide, so rows line up.
fn fixed(label: Label, width: f32) -> Stack {
    let cell = Stack::horizontal().width(Sizing::Fixed(width));
    cell.add(&label);
    cell
}

const WAVE: [f32; 20] =
    [4.0, 6.0, 5.0, 8.0, 7.0, 9.0, 6.0, 7.0, 10.0, 12.0, 11.0, 9.0, 10.0, 13.0, 12.0, 15.0, 14.0, 13.0, 16.0, 18.0];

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

// ---------------------------------------------------------------- More area charts

fn area_percent(panel: &Panel) -> &'static str {
    let chart = chart()
        .stack_mode(StackMode::Percent)
        .y_format(|v| format!("{v:.0}%"))
        .labels(["2019", "2020", "2021", "2022", "2023", "2024", "2025"])
        .series(Series::stacked_area("Coal", [38.0, 35.0, 36.0, 35.0, 33.0, 31.0, 29.0]))
        .series(Series::stacked_area("Gas", [23.0, 24.0, 23.0, 22.0, 23.0, 22.0, 22.0]))
        .series(Series::stacked_area("Renewables", [26.0, 28.0, 28.0, 30.0, 31.0, 34.0, 37.0]))
        .series(Series::stacked_area("Nuclear", [10.0, 10.0, 10.0, 9.0, 9.0, 9.0, 9.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Every year scaled to 100%: each area shows its share.
// Hovering shows the values and their shares.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .stack_mode(StackMode::Percent)
    .y_format(|v| format!("{v:.0}%"))
    .labels(["2019", "2020", "2021", "2022", "2023", "2024", "2025"])
    .series(Series::stacked_area("Coal", [38.0, 35.0, 36.0, 35.0, 33.0, 31.0, 29.0]))
    .series(Series::stacked_area("Gas", [23.0, 24.0, 23.0, 22.0, 23.0, 22.0, 22.0]))
    .series(Series::stacked_area("Renewables", [26.0, 28.0, 28.0, 30.0, 31.0, 34.0, 37.0]))
    .series(Series::stacked_area("Nuclear", [10.0, 10.0, 10.0, 9.0, 9.0, 9.0, 9.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- More bar charts

fn bars_horizontal(panel: &Panel) -> &'static str {
    let chart = chart()
        .horizontal(true)
        .data_labels(true)
        .legend(false)
        .y_format(|v| format!("{v:.0}k"))
        .labels(["Germany", "France", "Italy", "Spain", "Poland", "Netherlands"])
        .series(Series::bars("Visitors", [84.0, 68.0, 59.0, 48.0, 38.0, 18.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Categories down the side, bars growing to the right, values at their ends.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .horizontal(true)
    .data_labels(true)
    .legend(false)
    .y_format(|v| format!("{v:.0}k"))
    .labels(["Germany", "France", "Italy", "Spain", "Poland", "Netherlands"])
    .series(Series::bars("Visitors", [84.0, 68.0, 59.0, 48.0, 38.0, 18.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

const REGIONS: [(&str, [f32; 4]); 3] =
    [("North", [42.0, 48.0, 51.0, 60.0]), ("South", [30.0, 26.0, 35.0, 33.0]), ("West", [18.0, 24.0, 22.0, 30.0])];

fn bars_modes(panel: &Panel) -> &'static str {
    let chart = chart().animated(true).labels(["Q1", "Q2", "Q3", "Q4"]);
    for (name, values) in REGIONS {
        chart.add_series(Series::bars(name, values));
    }
    let buttons = Stack::horizontal().spacing(8.0);
    let modes = [("Grouped", 0), ("Stacked", 1), ("100% Stacked", 2)];
    for (text, mode) in modes {
        let button = Button::new(text);
        let c = chart.clone();
        button.on_click(move |_| {
            c.set_stack_mode(if mode == 2 { StackMode::Percent } else { StackMode::Normal });
            for (name, values) in REGIONS {
                c.set_series(if mode == 0 { Series::bars(name, values) } else { Series::stacked_bars(name, values) });
            }
        });
        buttons.add(&button);
    }
    panel.add_at(&buttons, 16.0, 16.0);
    panel.add_at(&chart, 16.0, 60.0);

    r#"// The same data grouped, stacked and 100% stacked. With .animated(true)
// the bars glide to their new places. Click a legend entry to hide a series.
let regions = [("North", [42.0, 48.0, 51.0, 60.0]), ("South", [30.0, 26.0, 35.0, 33.0]), ("West", [18.0, 24.0, 22.0, 30.0])];
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .animated(true)
    .labels(["Q1", "Q2", "Q3", "Q4"]);
for (name, values) in regions {
    chart.add_series(Series::bars(name, values));
}
let buttons = Stack::horizontal().spacing(8.0);
for (text, mode) in [("Grouped", 0), ("Stacked", 1), ("100% Stacked", 2)] {
    let button = Button::new(text);
    let c = chart.clone();
    button.on_click(move |_| {
        c.set_stack_mode(if mode == 2 { StackMode::Percent } else { StackMode::Normal });
        for (name, values) in regions {
            c.set_series(if mode == 0 { Series::bars(name, values) } else { Series::stacked_bars(name, values) });
        }
    });
    buttons.add(&button);
}
panel.add_at(&buttons, 16.0, 16.0);
panel.add_at(&chart, 16.0, 60.0);"#
}

fn bars_data_labels(panel: &Panel) -> &'static str {
    let chart = chart()
        .data_labels(true)
        .labels(["Mon", "Tue", "Wed", "Thu", "Fri"])
        .series(Series::stacked_bars("Done", [12.0, 9.0, 14.0, 11.0, 7.0]))
        .series(Series::stacked_bars("Open", [4.0, 6.0, 3.0, 5.0, 8.0]))
        .series(Series::line("Velocity", [14.0, 13.0, 15.0, 15.0, 13.0]).marker(Marker::Diamond));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Values written on stacked segments (where they fit) and above line points.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .data_labels(true)
    .labels(["Mon", "Tue", "Wed", "Thu", "Fri"])
    .series(Series::stacked_bars("Done", [12.0, 9.0, 14.0, 11.0, 7.0]))
    .series(Series::stacked_bars("Open", [4.0, 6.0, 3.0, 5.0, 8.0]))
    .series(Series::line("Velocity", [14.0, 13.0, 15.0, 15.0, 13.0]).marker(Marker::Diamond));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn bars_click(panel: &Panel) -> &'static str {
    let status = Label::new("Click a bar or a point.");
    let chart = chart()
        .labels(["Q1", "Q2", "Q3", "Q4"])
        .series(Series::bars("2025", [120.0, 135.0, 128.0, 160.0]))
        .series(Series::bars("2026", [140.0, 150.0, 171.0, 185.0]))
        .series(Series::line("Plan", [130.0, 145.0, 160.0, 175.0]).dashed(true));
    let s = status.clone();
    chart.on_click(move |_, hit| s.set_text(format!("{} in {}: {}", hit.name, hit.label, hit.value)));
    panel.add_at(&status, 16.0, 16.0);
    panel.add_at(&chart, 16.0, 48.0);

    r#"// on_click gets the bar under the pointer, or the series whose
// value is nearest at the clicked category.
let status = Label::new("Click a bar or a point.");
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Q1", "Q2", "Q3", "Q4"])
    .series(Series::bars("2025", [120.0, 135.0, 128.0, 160.0]))
    .series(Series::bars("2026", [140.0, 150.0, 171.0, 185.0]))
    .series(Series::line("Plan", [130.0, 145.0, 160.0, 175.0]).dashed(true));
let s = status.clone();
chart.on_click(move |_, hit| s.set_text(format!("{} in {}: {}", hit.name, hit.label, hit.value)));
panel.add_at(&status, 16.0, 16.0);
panel.add_at(&chart, 16.0, 48.0);"#
}

fn bars_log(panel: &Panel) -> &'static str {
    let chart = chart()
        .log_scale(true)
        .legend(false)
        .labels(["Bacteria", "Ant", "Mouse", "Cat", "Human", "Horse", "Elephant"])
        .series(Series::bars("Mass (g)", [0.001, 0.003, 20.0, 4000.0, 70000.0, 500000.0, 6000000.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// A log scale: every power of ten equally far apart.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .log_scale(true)
    .legend(false)
    .labels(["Bacteria", "Ant", "Mouse", "Cat", "Human", "Horse", "Elephant"])
    .series(Series::bars("Mass (g)", [0.001, 0.003, 20.0, 4000.0, 70000.0, 500000.0, 6000000.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- More line charts

fn lines_styles(panel: &Panel) -> &'static str {
    let chart = chart()
        .labels(MONTHS)
        .series(
            Series::line(
                "Actual",
                [42.0, 48.0, 51.0, 47.0, 60.0, 72.0, 80.0, f32::NAN, f32::NAN, f32::NAN, f32::NAN, f32::NAN],
            )
            .line_width(3.0),
        )
        .series(
            Series::line(
                "Forecast",
                [f32::NAN, f32::NAN, f32::NAN, f32::NAN, f32::NAN, f32::NAN, 80.0, 84.0, 86.0, 91.0, 95.0, 99.0],
            )
            .dashed(true)
            .marker(Marker::None),
        )
        .series(
            Series::line("Price tier", [30.0, 30.0, 30.0, 35.0, 35.0, 35.0, 35.0, 40.0, 40.0, 45.0, 45.0, 45.0])
                .step(true)
                .marker(Marker::Square),
        )
        .series(
            Series::line("Churn", [12.0, 14.0, 11.0, 13.0, 10.0, 9.0, 12.0, 11.0, 10.0, 8.0, 9.0, 7.0])
                .marker(Marker::Triangle),
        );
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Thick, dashed, stepped lines, and different point markers.
let nan = f32::NAN;
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Jan", "Feb", "Mar", /* ... */ "Dec"])
    .series(Series::line("Actual", [42.0, 48.0, 51.0, 47.0, 60.0, 72.0, 80.0, nan, nan, nan, nan, nan]).line_width(3.0))
    .series(Series::line("Forecast", [nan, nan, nan, nan, nan, nan, 80.0, 84.0, 86.0, 91.0, 95.0, 99.0])
        .dashed(true)
        .marker(Marker::None))
    .series(Series::line("Price tier", [30.0, 30.0, 30.0, 35.0, /* ... */ 45.0]).step(true).marker(Marker::Square))
    .series(Series::line("Churn", [12.0, 14.0, 11.0, 13.0, /* ... */ 7.0]).marker(Marker::Triangle));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn lines_dual_axis(panel: &Panel) -> &'static str {
    let chart = chart()
        .labels(MONTHS)
        .y_format(|v| format!("{v:.0} mm"))
        .y2_format(|v| format!("{v:.0}°"))
        .series(Series::bars("Rain", [78.0, 62.0, 55.0, 48.0, 60.0, 72.0, 85.0, 90.0, 70.0, 66.0, 80.0, 84.0]))
        .series(
            Series::line("Temperature", [1.0, 3.0, 8.0, 13.0, 18.0, 22.0, 25.0, 24.0, 19.0, 13.0, 7.0, 2.0])
                .right_axis(true)
                .color(Color::rgb(0xE0457B)),
        );
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Two value axes: rain on the left, temperature on the right.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Jan", "Feb", "Mar", /* ... */ "Dec"])
    .y_format(|v| format!("{v:.0} mm"))
    .y2_format(|v| format!("{v:.0}°"))
    .series(Series::bars("Rain", [78.0, 62.0, 55.0, /* ... */ 84.0]))
    .series(Series::line("Temperature", [1.0, 3.0, 8.0, /* ... */ 2.0])
        .right_axis(true)
        .color(Color::rgb(0xE0457B)));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn lines_references(panel: &Panel) -> &'static str {
    let chart = chart()
        .labels(MONTHS)
        .reference_band(60.0, 100.0, "Healthy")
        .reference_line(90.0, "Target")
        .annotation(4, 92.0, "Launch")
        .y_min(0.0)
        .y_max(120.0)
        .series(Series::line("Uptime score", [72.0, 75.0, 71.0, 80.0, 92.0, 95.0, 97.0, 94.0, 88.0, 91.0, 96.0, 99.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// A shaded band, a dashed target line and a note on one point.
// The axis is fixed to 0-120.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Jan", "Feb", "Mar", /* ... */ "Dec"])
    .reference_band(60.0, 100.0, "Healthy")
    .reference_line(90.0, "Target")
    .annotation(4, 92.0, "Launch")
    .y_min(0.0)
    .y_max(120.0)
    .series(Series::line("Uptime score", [72.0, 75.0, 71.0, 80.0, 92.0, /* ... */ 99.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn lines_crosshair(panel: &Panel) -> &'static str {
    let chart = chart().crosshair(true).y_ticks(3).y_format(|v| format!("${v:.0}")).curved(true).labels(MONTHS).series(
        Series::area("Revenue", [320.0, 380.0, 350.0, 440.0, 520.0, 490.0, 610.0, 660.0, 580.0, 700.0, 770.0, 840.0]),
    );
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Guide lines through the pointer, the value under it on the axis,
// money values and only about three value steps.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .crosshair(true)
    .y_ticks(3)
    .y_format(|v| format!("${v:.0}"))
    .curved(true)
    .labels(["Jan", "Feb", "Mar", /* ... */ "Dec"])
    .series(Series::area("Revenue", [320.0, 380.0, 350.0, /* ... */ 840.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn lines_zoom(panel: &Panel) -> &'static str {
    let days: Vec<String> = (1..=120).map(|d| format!("Day {d}")).collect();
    let load: Vec<f32> =
        (0..120).map(|i| 50.0 + (i as f32 * 0.21).sin() * 20.0 + (i as f32 * 1.3).cos() * 6.0).collect();
    let chart = chart().zoomable(true).labels(days).series(Series::line("Load", load));
    chart.set_window(30, 30);
    let reset = Button::new("Show all");
    let c = chart.clone();
    reset.on_click(move |_| c.reset_zoom());
    panel.add_at(&Label::new("Wheel over the plot to zoom, drag to pan."), 16.0, 16.0);
    panel.add_at(&reset, 16.0, 44.0);
    panel.add_at(&chart, 16.0, 88.0);

    r#"// .zoomable(true): the wheel zooms into the categories around the
// pointer, dragging pans. Starts zoomed in on days 31-60.
let days: Vec<String> = (1..=120).map(|d| format!("Day {d}")).collect();
let load: Vec<f32> = (0..120).map(|i| 50.0 + (i as f32 * 0.21).sin() * 20.0 + (i as f32 * 1.3).cos() * 6.0).collect();
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .zoomable(true)
    .labels(days)
    .series(Series::line("Load", load));
chart.set_window(30, 30);
let reset = Button::new("Show all");
let c = chart.clone();
reset.on_click(move |_| c.reset_zoom());
panel.add_at(&Label::new("Wheel over the plot to zoom, drag to pan."), 16.0, 16.0);
panel.add_at(&reset, 16.0, 44.0);
panel.add_at(&chart, 16.0, 88.0);"#
}

/// Repeatable made-up values for round `seed`.
fn wobble(seed: u32, n: usize, base: f32) -> Vec<f32> {
    (0..n).map(|i| base + ((i as f32 + seed as f32 * 1.7) * 1.3).sin().abs() * 30.0).collect()
}

fn lines_animated(panel: &Panel) -> &'static str {
    let chart = chart()
        .animated(true)
        .labels(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"])
        .series(Series::area("Sessions", wobble(0, 7, 40.0)))
        .series(Series::line("Errors", wobble(1, 7, 5.0)));
    let round = Rc::new(Cell::new(1));
    let next = Button::new("New data");
    let c = chart.clone();
    next.on_click(move |_| {
        round.set(round.get() + 1);
        c.set_series(Series::area("Sessions", wobble(round.get(), 7, 40.0)));
        c.set_series(Series::line("Errors", wobble(round.get() + 7, 7, 5.0)));
    });
    panel.add_at(&next, 16.0, 16.0);
    panel.add_at(&chart, 16.0, 60.0);

    r#"// .animated(true): grows in when first shown, then glides to new
// data on set_series (and when a legend entry is clicked).
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .animated(true)
    .labels(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"])
    .series(Series::area("Sessions", wobble(0, 7, 40.0)))
    .series(Series::line("Errors", wobble(1, 7, 5.0)));
let round = Rc::new(Cell::new(1));
let next = Button::new("New data");
let c = chart.clone();
next.on_click(move |_| {
    round.set(round.get() + 1);
    c.set_series(Series::area("Sessions", wobble(round.get(), 7, 40.0)));
    c.set_series(Series::line("Errors", wobble(round.get() + 7, 7, 5.0)));
});
panel.add_at(&next, 16.0, 16.0);
panel.add_at(&chart, 16.0, 60.0);"#
}

// ---------------------------------------------------------------- More pies and donuts

fn pie_labels(panel: &Panel) -> &'static str {
    let status = Label::new("Click a slice. Click a legend entry to hide it.");
    let pie = PieChart::new()
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(240.0))
        .slice_labels(true)
        .animated(true)
        .start_angle(-30.0)
        .slice("Chrome", 64.0)
        .slice("Safari", 19.0)
        .slice("Edge", 5.0)
        .slice("Firefox", 3.0)
        .slice("Other", 9.0);
    let s = status.clone();
    pie.on_click(move |_, index, name| s.set_text(format!("Slice {index}: {name}")));
    panel.add_at(&status, 16.0, 16.0);
    panel.add_at(&pie, 16.0, 48.0);

    r#"// Shares on the slices, a sweep-in animation, a turned start and clicks.
let status = Label::new("Click a slice. Click a legend entry to hide it.");
let pie = PieChart::new()
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(240.0))
    .slice_labels(true)
    .animated(true)
    .start_angle(-30.0)
    .slice("Chrome", 64.0)
    .slice("Safari", 19.0)
    .slice("Edge", 5.0)
    .slice("Firefox", 3.0)
    .slice("Other", 9.0);
let s = status.clone();
pie.on_click(move |_, index, name| s.set_text(format!("Slice {index}: {name}")));
panel.add_at(&status, 16.0, 16.0);
panel.add_at(&pie, 16.0, 48.0);"#
}

fn donut_center(panel: &Panel) -> &'static str {
    let donut = PieChart::donut()
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(240.0))
        .center_text("72%")
        .center_label("Storage used")
        .slice_labels(true)
        .format(|v| format!("{v:.0} GB"))
        .slice("Photos", 140.0)
        .slice("Apps", 92.0)
        .slice("Mail", 38.0)
        .slice_colored("Free", 106.0, Color::rgb(0x3A3D46));
    panel.add_at(&donut, 16.0, 16.0);

    r#"// Own text in the hole (hovering a slice still shows its value).
let donut = PieChart::donut()
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(240.0))
    .center_text("72%")
    .center_label("Storage used")
    .slice_labels(true)
    .format(|v| format!("{v:.0} GB"))
    .slice("Photos", 140.0)
    .slice("Apps", 92.0)
    .slice("Mail", 38.0)
    .slice_colored("Free", 106.0, Color::rgb(0x3A3D46));
panel.add_at(&donut, 16.0, 16.0);"#
}

fn donut_half(panel: &Panel) -> &'static str {
    let donut = PieChart::new()
        .hole(0.65)
        .start_angle(-90.0)
        .sweep(180.0)
        .animated(true)
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(220.0))
        .center_label("Seats")
        .slice_colored("Left", 152.0, Color::rgb(0xE0457B))
        .slice_colored("Green", 48.0, Color::rgb(0x3FB68B))
        .slice_colored("Center", 97.0, Color::rgb(0xF2A33A))
        .slice_colored("Right", 133.0, Color::rgb(0x4F7DF3));
    panel.add_at(&donut, 16.0, 16.0);

    r#"// A half donut: start at -90 degrees (left) and sweep 180.
let donut = PieChart::new()
    .hole(0.65)
    .start_angle(-90.0)
    .sweep(180.0)
    .animated(true)
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(220.0))
    .center_label("Seats")
    .slice_colored("Left", 152.0, Color::rgb(0xE0457B))
    .slice_colored("Green", 48.0, Color::rgb(0x3FB68B))
    .slice_colored("Center", 97.0, Color::rgb(0xF2A33A))
    .slice_colored("Right", 133.0, Color::rgb(0x4F7DF3));
panel.add_at(&donut, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- More radar charts

fn radar_circular(panel: &Panel) -> &'static str {
    let status = Label::new("Click a spoke.");
    let radar = RadarChart::new()
        .width(Sizing::Fixed(440.0))
        .height(Sizing::Fixed(320.0))
        .circular(true)
        .max(Some(100.0))
        .format(|v| format!("{v:.0}%"))
        .axes(["Attack", "Defense", "Speed", "Stamina", "Skill"])
        .series(Series::area("Player", [80.0, 55.0, 90.0, 70.0, 65.0]))
        .series(Series::line("League average", [60.0, 60.0, 60.0, 60.0, 60.0]).dashed(true));
    let s = status.clone();
    radar.on_click(move |_, _, axis| s.set_text(format!("Clicked: {axis}")));
    panel.add_at(&status, 16.0, 16.0);
    panel.add_at(&radar, 16.0, 48.0);

    r#"// Round rings, a dashed series, percent values and spoke clicks.
let status = Label::new("Click a spoke.");
let radar = RadarChart::new()
    .width(Sizing::Fixed(440.0))
    .height(Sizing::Fixed(320.0))
    .circular(true)
    .max(Some(100.0))
    .format(|v| format!("{v:.0}%"))
    .axes(["Attack", "Defense", "Speed", "Stamina", "Skill"])
    .series(Series::area("Player", [80.0, 55.0, 90.0, 70.0, 65.0]))
    .series(Series::line("League average", [60.0, 60.0, 60.0, 60.0, 60.0]).dashed(true));
let s = status.clone();
radar.on_click(move |_, _, axis| s.set_text(format!("Clicked: {axis}")));
panel.add_at(&status, 16.0, 16.0);
panel.add_at(&radar, 16.0, 48.0);"#
}

// ---------------------------------------------------------------- More scatter charts

fn scatter_trend(panel: &Panel) -> &'static str {
    let chart = ScatterChart::new()
        .width(Sizing::Fixed(560.0))
        .height(Sizing::Fixed(320.0))
        .x_title("Height (cm)")
        .y_title("Weight (kg)")
        .y_format(|v| format!("{v:.0} kg"))
        .series(ScatterSeries::new("Group A", cloud(30, 0.0, 155.0, 0.8)).trend_line(true))
        .series(ScatterSeries::new("Group B", cloud(30, 50.0, 165.0, 1.0)).trend_line(true).marker(Marker::Diamond));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// A best-fit line per series, diamond markers and a y format.
let chart = ScatterChart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(320.0))
    .x_title("Height (cm)")
    .y_title("Weight (kg)")
    .y_format(|v| format!("{v:.0} kg"))
    .series(ScatterSeries::new("Group A", points_a).trend_line(true))
    .series(ScatterSeries::new("Group B", points_b).trend_line(true).marker(Marker::Diamond));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn scatter_log(panel: &Panel) -> &'static str {
    let status = Label::new("Click a point. Click a legend entry to hide its series.");
    let chart = ScatterChart::new()
        .width(Sizing::Fixed(560.0))
        .height(Sizing::Fixed(320.0))
        .x_title("Population")
        .y_title("Area (km²)")
        .x_log(true)
        .y_log(true)
        .series(ScatterSeries::new(
            "Cities",
            [(3.0e6, 890.0), (8.0e5, 220.0), (1.3e7, 2190.0), (2.1e5, 52.0), (4.5e4, 19.0)],
        ))
        .series(
            ScatterSeries::new("Countries", [(8.3e7, 357000.0), (6.0e5, 2590.0), (3.3e8, 9.8e6), (1.0e7, 92000.0)])
                .marker(Marker::Square),
        );
    let s = status.clone();
    chart.on_click(move |_, hit| s.set_text(format!("{} #{}: {} people, {} km²", hit.name, hit.index, hit.x, hit.y)));
    panel.add_at(&status, 16.0, 16.0);
    panel.add_at(&chart, 16.0, 48.0);

    r#"// Both axes logarithmic, so values from tens to millions fit.
let status = Label::new("Click a point. Click a legend entry to hide its series.");
let chart = ScatterChart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(320.0))
    .x_title("Population")
    .y_title("Area (km²)")
    .x_log(true)
    .y_log(true)
    .series(ScatterSeries::new("Cities", [(3.0e6, 890.0), (8.0e5, 220.0), /* ... */]))
    .series(ScatterSeries::new("Countries", [(8.3e7, 357000.0), /* ... */]).marker(Marker::Square));
let s = status.clone();
chart.on_click(move |_, hit| s.set_text(format!("{} #{}: {} people, {} km²", hit.name, hit.index, hit.x, hit.y)));
panel.add_at(&status, 16.0, 16.0);
panel.add_at(&chart, 16.0, 48.0);"#
}

// ---------------------------------------------------------------- More sparklines

fn sparkline_extras(panel: &Panel) -> &'static str {
    let rows = Stack::vertical().spacing(12.0);
    let results = [1.0, 1.0, -1.0, 1.0, 0.0, -1.0, -1.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0];
    let profit = [4.0, -2.0, 3.0, 6.0, -4.0, -1.0, 5.0, 7.0, -3.0, 2.0, 6.0, -2.0];
    let items: [(&str, Sparkline); 3] = [
        ("Win/loss", Sparkline::new(results).kind(SparkKind::WinLoss).width(Sizing::Fixed(160.0))),
        ("Extremes", Sparkline::new(WAVE).show_extremes(true).reference_line(10.0).width(Sizing::Fixed(160.0))),
        (
            "Profit",
            Sparkline::new(profit)
                .kind(SparkKind::Bars)
                .negative_color(Color::rgb(0xE0566B))
                .width(Sizing::Fixed(160.0)),
        ),
    ];
    for (name, spark) in items {
        let row = Stack::horizontal().spacing(12.0).content_align(Align::Center);
        row.add(&fixed(Label::new(name), 80.0));
        row.add(&spark);
        rows.add(&row);
    }
    panel.add_at(&rows, 16.0, 16.0);

    r#"// A win/loss strip (only the sign counts), the lowest and highest
// value marked with a dashed reference line, and red bars below zero.
let results = [1.0, 1.0, -1.0, 1.0, 0.0, -1.0, /* ... */];
let wins = Sparkline::new(results).kind(SparkKind::WinLoss).width(Sizing::Fixed(160.0));
let extremes = Sparkline::new(values).show_extremes(true).reference_line(10.0).width(Sizing::Fixed(160.0));
let profit = Sparkline::new([4.0, -2.0, 3.0, 6.0, -4.0, /* ... */])
    .kind(SparkKind::Bars)
    .negative_color(Color::rgb(0xE0566B))
    .width(Sizing::Fixed(160.0));"#
}

// ---------------------------------------------------------------- More bar lists and segments

fn bar_list_top(panel: &Panel) -> &'static str {
    let status = Label::new("Click a row.");
    let list = BarList::new()
        .width(Sizing::Fixed(420.0))
        .max_rows(4)
        .show_share(true)
        .item("/home", 843.0)
        .item("/imprint", 46.0)
        .item("/cancellation", 3.0)
        .item("/blocks", 108.0)
        .item("/documentation", 384.0)
        .item("/pricing", 212.0)
        .item("/blog", 95.0);
    let s = status.clone();
    list.on_click(move |_, name, value| s.set_text(format!("{name}: {value} visits")));
    panel.add_at(&status, 16.0, 16.0);
    panel.add_at(&list, 16.0, 48.0);

    r#"// The top 4 rows with their share of the total, and row clicks.
let status = Label::new("Click a row.");
let list = BarList::new()
    .width(Sizing::Fixed(420.0))
    .max_rows(4)
    .show_share(true)
    .item("/home", 843.0)
    .item("/imprint", 46.0)
    .item("/cancellation", 3.0)
    .item("/blocks", 108.0)
    .item("/documentation", 384.0)
    .item("/pricing", 212.0)
    .item("/blog", 95.0);
let s = status.clone();
list.on_click(move |_, name, value| s.set_text(format!("{name}: {value} visits")));
panel.add_at(&status, 16.0, 16.0);
panel.add_at(&list, 16.0, 48.0);"#
}

fn segment_labels(panel: &Panel) -> &'static str {
    let status = Label::new("Click a part.");
    let bar = BarSegment::new()
        .width(Sizing::Fixed(420.0))
        .thickness(22.0)
        .inline_labels(true)
        .legend_values(true)
        .format(|v| format!("${v:.0}"))
        .segment("Product", 5200.0)
        .segment("Services", 2600.0)
        .segment("Support", 1300.0)
        .segment("Other", 400.0);
    let s = status.clone();
    bar.on_click(move |_, index, name| s.set_text(format!("Part {index}: {name}")));
    panel.add_at(&status, 16.0, 16.0);
    panel.add_at(&bar, 16.0, 52.0);

    r#"// Shares written on the parts, values in the legend, and clicks.
let status = Label::new("Click a part.");
let bar = BarSegment::new()
    .width(Sizing::Fixed(420.0))
    .thickness(22.0)
    .inline_labels(true)
    .legend_values(true)
    .format(|v| format!("${v:.0}"))
    .segment("Product", 5200.0)
    .segment("Services", 2600.0)
    .segment("Support", 1300.0)
    .segment("Other", 400.0);
let s = status.clone();
bar.on_click(move |_, index, name| s.set_text(format!("Part {index}: {name}")));
panel.add_at(&status, 16.0, 16.0);
panel.add_at(&bar, 16.0, 52.0);"#
}

// ---------------------------------------------------------------- Heatmap

const HEATMAP: &[Variant] = &[("Activity", heatmap_activity), ("Values & Click", heatmap_values)];

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Made-up activity per weekday (rows) and hour (columns).
fn activity() -> Vec<Vec<f32>> {
    (0..7)
        .map(|d| {
            (0..24)
                .map(|h| {
                    let work = if d < 5 { 1.0 } else { 0.4 };
                    let day = (-((h as f32 - 14.0) / 4.5).powi(2)).exp();
                    ((day * 90.0 * work) + ((d * 24 + h) as f32 * 0.7).sin().abs() * 10.0).round()
                })
                .collect()
        })
        .collect()
}

fn heatmap_activity(panel: &Panel) -> &'static str {
    let map = Heatmap::new()
        .width(Sizing::Fixed(600.0))
        .height(Sizing::Fixed(260.0))
        .rows(WEEKDAYS)
        .columns((0..24).map(|h| format!("{h}h")))
        .values(activity());
    panel.add_at(&map, 16.0, 16.0);

    r#"// Activity per weekday and hour. Hover a cell for its value.
let map = Heatmap::new()
    .width(Sizing::Fixed(600.0))
    .height(Sizing::Fixed(260.0))
    .rows(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"])
    .columns((0..24).map(|h| format!("{h}h")))
    .values(activity); // one Vec<f32> per row
panel.add_at(&map, 16.0, 16.0);"#
}

fn heatmap_values(panel: &Panel) -> &'static str {
    let status = Label::new("Click a cell.");
    let map = Heatmap::new()
        .width(Sizing::Fixed(520.0))
        .height(Sizing::Fixed(260.0))
        .rows(["North", "South", "East", "West"])
        .columns(["Q1", "Q2", "Q3", "Q4"])
        .show_values(true)
        .colors(Color::rgb(0xE0566B), Color::rgb(0x3FB68B))
        .range(-10.0, 10.0)
        .format(|v| format!("{v:+.1}%"))
        .values(vec![
            vec![4.2, 6.1, -1.5, 8.0],
            vec![-3.4, -0.8, 2.2, 1.0],
            vec![7.5, 9.1, 5.0, f32::NAN],
            vec![-8.2, -4.0, 0.5, 3.3],
        ]);
    let s = status.clone();
    map.on_click(move |_, row, col, v| s.set_text(format!("Row {row}, column {col}: {v:+.1}%")));
    panel.add_at(&status, 16.0, 16.0);
    panel.add_at(&map, 16.0, 48.0);

    r#"// Values in the cells, red-to-green colors over a fixed range,
// a missing value (NAN) left blank, and cell clicks.
let status = Label::new("Click a cell.");
let map = Heatmap::new()
    .width(Sizing::Fixed(520.0))
    .height(Sizing::Fixed(260.0))
    .rows(["North", "South", "East", "West"])
    .columns(["Q1", "Q2", "Q3", "Q4"])
    .show_values(true)
    .colors(Color::rgb(0xE0566B), Color::rgb(0x3FB68B))
    .range(-10.0, 10.0)
    .format(|v| format!("{v:+.1}%"))
    .values(vec![
        vec![4.2, 6.1, -1.5, 8.0],
        vec![-3.4, -0.8, 2.2, 1.0],
        vec![7.5, 9.1, 5.0, f32::NAN],
        vec![-8.2, -4.0, 0.5, 3.3],
    ]);
let s = status.clone();
map.on_click(move |_, row, col, v| s.set_text(format!("Row {row}, column {col}: {v:+.1}%")));
panel.add_at(&status, 16.0, 16.0);
panel.add_at(&map, 16.0, 48.0);"#
}

// ---------------------------------------------------------------- Funnel

const FUNNEL: &[Variant] = &[("Basic", funnel_basic), ("Colorful & Click", funnel_colorful)];

fn funnel_basic(panel: &Panel) -> &'static str {
    let funnel = FunnelChart::new()
        .width(Sizing::Fixed(520.0))
        .height(Sizing::Fixed(260.0))
        .stage("Visited", 12000.0)
        .stage("Signed up", 4300.0)
        .stage("Activated", 2600.0)
        .stage("Subscribed", 860.0)
        .stage("Renewed", 540.0);
    panel.add_at(&funnel, 16.0, 16.0);

    r#"// Each stage as wide as its value, with its share of the first.
// Hover a stage for the share of the stage before.
let funnel = FunnelChart::new()
    .width(Sizing::Fixed(520.0))
    .height(Sizing::Fixed(260.0))
    .stage("Visited", 12000.0)
    .stage("Signed up", 4300.0)
    .stage("Activated", 2600.0)
    .stage("Subscribed", 860.0)
    .stage("Renewed", 540.0);
panel.add_at(&funnel, 16.0, 16.0);"#
}

fn funnel_colorful(panel: &Panel) -> &'static str {
    let status = Label::new("Click a stage.");
    let funnel = FunnelChart::new()
        .width(Sizing::Fixed(520.0))
        .height(Sizing::Fixed(220.0))
        .colorful(true)
        .format(|v| format!("{v:.0} leads"))
        .stage("Contacted", 820.0)
        .stage("Qualified", 410.0)
        .stage("Proposal", 160.0)
        .stage("Won", 64.0);
    let s = status.clone();
    funnel.on_click(move |_, index, name| s.set_text(format!("Stage {index}: {name}")));
    panel.add_at(&status, 16.0, 16.0);
    panel.add_at(&funnel, 16.0, 48.0);

    r#"// A palette color per stage, a value format and clicks.
let status = Label::new("Click a stage.");
let funnel = FunnelChart::new()
    .width(Sizing::Fixed(520.0))
    .height(Sizing::Fixed(220.0))
    .colorful(true)
    .format(|v| format!("{v:.0} leads"))
    .stage("Contacted", 820.0)
    .stage("Qualified", 410.0)
    .stage("Proposal", 160.0)
    .stage("Won", 64.0);
let s = status.clone();
funnel.on_click(move |_, index, name| s.set_text(format!("Stage {index}: {name}")));
panel.add_at(&status, 16.0, 16.0);
panel.add_at(&funnel, 16.0, 48.0);"#
}

// ---------------------------------------------------------------- Gauge

const GAUGE: &[Variant] = &[("Basic", gauge_basic), ("Bands & Needle", gauge_bands)];

fn gauge_basic(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(24.0);
    let cpu = Gauge::new(0.0, 100.0).value(72.0).label("CPU").format(|v| format!("{v:.0}%"));
    let disk = Gauge::new(0.0, 512.0).value(380.0).label("Disk").format(|v| format!("{v:.0} GB")).sweep(180.0);
    let ring =
        Gauge::new(0.0, 10.0).value(6.5).label("Rating").sweep(360.0).thickness(0.12).color(Color::rgb(0x9B6BF2));
    row.add(&cpu);
    row.add(&disk);
    row.add(&ring);
    panel.add_at(&row, 16.0, 16.0);

    let more = Button::new("+10%");
    let c = cpu.clone();
    more.on_click(move |_| c.set_value(if c.get() >= 100.0 { 0.0 } else { c.get() + 10.0 }));
    panel.add_at(&more, 16.0, 200.0);

    r#"// One value between a minimum and a maximum. set_value glides.
let cpu = Gauge::new(0.0, 100.0).value(72.0).label("CPU").format(|v| format!("{v:.0}%"));
let disk = Gauge::new(0.0, 512.0).value(380.0).label("Disk").format(|v| format!("{v:.0} GB")).sweep(180.0);
let ring = Gauge::new(0.0, 10.0)
    .value(6.5)
    .label("Rating")
    .sweep(360.0)
    .thickness(0.12)
    .color(Color::rgb(0x9B6BF2));
let row = Stack::horizontal().spacing(24.0);
row.add(&cpu);
row.add(&disk);
row.add(&ring);
panel.add_at(&row, 16.0, 16.0);

let more = Button::new("+10%");
let c = cpu.clone();
more.on_click(move |_| c.set_value(if c.get() >= 100.0 { 0.0 } else { c.get() + 10.0 }));
panel.add_at(&more, 16.0, 200.0);"#
}

fn gauge_bands(panel: &Panel) -> &'static str {
    let gauge = Gauge::new(0.0, 220.0)
        .width(Sizing::Fixed(320.0))
        .height(Sizing::Fixed(220.0))
        .value(130.0)
        .needle(true)
        .label("km/h")
        .format(|v| format!("{v:.0}"))
        .band(0.0, 130.0, Color::rgb(0x3FB68B))
        .band(130.0, 180.0, Color::rgb(0xF2A33A))
        .band(180.0, 220.0, Color::rgb(0xE0566B));
    let buttons = Stack::horizontal().spacing(8.0);
    for speed in [50.0, 130.0, 200.0] {
        let button = Button::new(format!("{speed:.0}"));
        let g = gauge.clone();
        button.on_click(move |_| g.set_value(speed));
        buttons.add(&button);
    }
    panel.add_at(&gauge, 16.0, 16.0);
    panel.add_at(&buttons, 16.0, 248.0);

    r#"// Colored bands on the track, a needle, and the arc in the
// color of the band the value is in.
let gauge = Gauge::new(0.0, 220.0)
    .width(Sizing::Fixed(320.0))
    .height(Sizing::Fixed(220.0))
    .value(130.0)
    .needle(true)
    .label("km/h")
    .format(|v| format!("{v:.0}"))
    .band(0.0, 130.0, Color::rgb(0x3FB68B))
    .band(130.0, 180.0, Color::rgb(0xF2A33A))
    .band(180.0, 220.0, Color::rgb(0xE0566B));
let buttons = Stack::horizontal().spacing(8.0);
for speed in [50.0, 130.0, 200.0] {
    let button = Button::new(format!("{speed:.0}"));
    let g = gauge.clone();
    button.on_click(move |_| g.set_value(speed));
    buttons.add(&button);
}
panel.add_at(&gauge, 16.0, 16.0);
panel.add_at(&buttons, 16.0, 248.0);"#
}

// ---------------------------------------------------------------- Live

const LIVE: &[Variant] = &[("Live", live)];

/// Three signals scrolling past, updated as often as picked, with the
/// frames per second actually drawn and the renderer drawing them.
fn live(panel: &Panel) -> &'static str {
    const POINTS: usize = 240;
    let chart = chart().width(Sizing::Fixed(720.0)).y_min(-1.6).y_max(1.6).y_format(|v| format!("{v:.1}")).legend(true);
    let fps = Label::new("FPS: …");
    // 0: every frame (smooth: one update per frame shown).
    let rates: [(&str, u64); 3] = [("Every frame", 0), ("60 updates/s", 16), ("30 updates/s", 33)];
    let rate = ComboBox::new(rates.iter().map(|(name, _)| *name)).selected(0);
    let bar = Stack::horizontal().spacing(12.0);
    bar.add(&rate);
    bar.add(&fps);
    panel.add_at(&bar, 16.0, 16.0);
    panel.add_at(&chart, 16.0, 64.0);

    // The signals: a sine, a faster one with a wobble, and noise.
    // Scrolls by the time passed, 60 points a second, so the speed is the
    // same at any update rate or FPS; more updates only make it smoother.
    let began = Instant::now();
    let update = {
        let chart = chart.clone();
        move || {
            let shift = began.elapsed().as_secs_f32() * 60.0;
            let at = |i: usize| (shift + i as f32) * 0.05;
            let hash = |n: u64| {
                let mut x = n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
                x ^= x >> 29;
                (x % 1000) as f32 / 1000.0 - 0.5
            };
            // Bumps several points wide, so they slide along with the
            // rest instead of each point jumping on its own.
            let smooth = |x: f32| {
                let (n, f) = (x.floor() as u64, x.fract());
                let f = f * f * (3.0 - 2.0 * f);
                hash(n) + (hash(n + 1) - hash(n)) * f
            };
            let noise = |i: usize| {
                let x = shift + i as f32;
                smooth(x / 9.0) + smooth(x / 3.5 + 1000.0) * 0.35
            };
            let wave: Vec<f32> = (0..POINTS).map(|i| at(i).sin()).collect();
            let fast: Vec<f32> = (0..POINTS).map(|i| (at(i) * 3.1).sin() * 0.6 + (at(i) * 0.4).cos() * 0.3).collect();
            let rough: Vec<f32> = (0..POINTS).map(|i| noise(i) * 0.8 - 1.0).collect();
            chart.clear_series();
            chart.add_series(Series::line("Sine", wave));
            chart.add_series(Series::line("Wobble", fast));
            chart.add_series(Series::area("Noise", rough));
        }
    };
    update();
    let ticker = Rc::new(std::cell::RefCell::new(None::<Timer>));
    let start_ticker = {
        let (ticker, timers) = (ticker.clone(), super::page_timers());
        move |ms: u64| {
            if let Some(old) = ticker.borrow_mut().take() {
                old.stop();
            }
            let timer =
                if ms == 0 { every_frame(update.clone()) } else { every(Duration::from_millis(ms), update.clone()) };
            timers.borrow_mut().push(timer.clone());
            *ticker.borrow_mut() = Some(timer);
        }
    };
    start_ticker(rates[0].1);
    rate.on_change(move |combo| {
        if let Some(i) = combo.selected_index() {
            start_ticker(rates[i].1);
        }
    });

    // Frames drawn over the last half second.
    let mut last = (Instant::now(), frames_drawn());
    super::page_timer(every(Duration::from_millis(500), move || {
        let (now, frames) = (Instant::now(), frames_drawn());
        let per_second = (frames - last.1) as f32 / (now - last.0).as_secs_f32();
        last = (now, frames);
        let backend = active_backend().map_or("…".to_string(), |b| b.to_string());
        fps.set_text(format!("{per_second:.0} FPS · {backend}"));
    }));

    r#"// Redraw the series on a timer; count frames to show FPS.
let chart = Chart::new().width(Sizing::Fixed(720.0)).height(Sizing::Fixed(300.0)).y_min(-1.6).y_max(1.6);
let fps = Label::new("FPS: …");
// Move by the time passed, not per tick, so the speed doesn't depend on FPS.
let began = Instant::now();
// every_frame: one update per frame shown, at that frame's time.
every_frame(move || {
    let shift = began.elapsed().as_secs_f32() * 60.0;
    let wave: Vec<f32> = (0..240).map(|i| ((shift + i as f32) * 0.05).sin()).collect();
    chart.clear_series();
    chart.add_series(Series::line("Sine", wave));
});
let mut last = (Instant::now(), frames_drawn());
every(Duration::from_millis(500), move || {
    let (now, frames) = (Instant::now(), frames_drawn());
    let per_second = (frames - last.1) as f32 / (now - last.0).as_secs_f32();
    last = (now, frames);
    fps.set_text(format!("{per_second:.0} FPS"));
});"#
}
