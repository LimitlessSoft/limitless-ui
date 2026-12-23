//! Full frames (layout + paint) of the heavier widgets.

mod common;

use common::{buffer, font, frame, lay_out, Rng, H, LOREM, W};
use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};
use limitless_ui::prelude::*;

fn values(n: usize, seed: u64) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    let mut v = 50.0;
    (0..n)
        .map(|_| {
            v += rng.range(-5.0, 5.0);
            v
        })
        .collect()
}

fn charts(c: &mut Criterion) {
    let text = font();
    let mut buf = buffer(W, H);
    let mut g = c.benchmark_group("chart");
    g.sample_size(20);

    for n in [100usize, 2000] {
        let chart = Chart::new()
            .width(Sizing::Fill)
            .height(Sizing::Fill)
            .series(Series::line("a", values(n, 1)))
            .series(Series::line("b", values(n, 2)))
            .series(Series::line("c", values(n, 3)));
        g.bench_function(BenchmarkId::new("line_3_series", n), |b| {
            b.iter(|| frame(&chart, &text, &mut buf, W, H))
        });
    }

    let bars = Chart::new()
        .width(Sizing::Fill)
        .height(Sizing::Fill)
        .series(Series::bars("a", values(200, 4)))
        .series(Series::bars("b", values(200, 5)));
    g.bench_function("bars_2x200", |b| b.iter(|| frame(&bars, &text, &mut buf, W, H)));

    let area = Chart::new()
        .width(Sizing::Fill)
        .height(Sizing::Fill)
        .curved(true)
        .series(Series::stacked_area("a", values(500, 6)))
        .series(Series::stacked_area("b", values(500, 7)));
    g.bench_function("stacked_area_curved_2x500", |b| {
        b.iter(|| frame(&area, &text, &mut buf, W, H))
    });
    g.finish();
}

fn tables(c: &mut Criterion) {
    let text = font();
    let mut buf = buffer(W, H);
    let mut g = c.benchmark_group("table");
    g.sample_size(20);
    for n in [100usize, 10_000] {
        let rows: Vec<[String; 5]> = (0..n)
            .map(|i| {
                [
                    format!("item {i}"),
                    format!("group {}", i % 7),
                    format!("{}", i * 3),
                    format!("{:.2}", i as f32 / 7.0),
                    "ok".into(),
                ]
            })
            .collect();
        let table = Table::new(["Name", "Group", "Value", "Ratio", "Status"]).rows(rows);
        g.bench_function(BenchmarkId::new("frame", n), |b| {
            b.iter(|| frame(&table, &text, &mut buf, W, H))
        });
    }
    g.finish();
}

fn editors(c: &mut Criterion) {
    let text = font();
    let mut buf = buffer(W, H);
    let mut g = c.benchmark_group("editor");
    g.sample_size(20);

    let doc: String = (0..2000).map(|i| format!("{i:>5}  {LOREM}\n")).collect();
    let area = TextArea::new().width(W as f32).rows(60).line_numbers(true);
    area.set_text(doc.clone());
    g.bench_function("textarea_2000_lines", |b| {
        b.iter(|| frame(&area, &text, &mut buf, W, H))
    });

    let code: String = (0..300)
        .map(|i| format!("fn f{i}(x: u32) -> u32 {{ x * {i} + 1 }} // {LOREM}\n"))
        .collect();
    let block = CodeBlock::new(code).width(W as f32).line_numbers(true);
    g.bench_function("code_block_300_lines", |b| {
        b.iter(|| frame(&block, &text, &mut buf, W, H))
    });
    g.finish();
}

/// A mixed page, roughly what an app screen looks like.
fn dashboard(c: &mut Criterion) {
    let text = font();
    let mut buf = buffer(W, H);

    let page = Stack::vertical().spacing(12.0).padding(16.0);
    let toolbar = Flow::new().spacing(8.0);
    for i in 0..12 {
        toolbar.add(&Button::new(format!("Action {i}")));
    }
    page.add(&toolbar);

    let row = Stack::horizontal().spacing(12.0);
    for s in 0..3 {
        row.add(
            &Chart::new()
                .width(Sizing::Fixed(600.0))
                .height(Sizing::Fixed(300.0))
                .series(Series::line("v", values(300, 10 + s))),
        );
    }
    page.add(&row);

    let form = Grid::new(4).spacing(8.0);
    for i in 0..8 {
        form.add(&Label::new(format!("Field {i}")));
        form.add(&TextBox::new());
    }
    page.add(&form);

    let rows: Vec<[String; 3]> = (0..500)
        .map(|i| [format!("row {i}"), format!("{}", i * 7), "ok".into()])
        .collect();
    page.add(&Table::new(["Name", "Value", "Status"]).rows(rows));

    let mut g = c.benchmark_group("dashboard");
    g.sample_size(20);
    g.bench_function("frame", |b| b.iter(|| frame(&page, &text, &mut buf, W, H)));

    // Partial redraws: the same page through a `Frame`, which only redraws
    // what changed since the previous frame.
    lay_out(&page, &text, W, H);
    let paint = |canvas: &mut Canvas, input: &Input| {
        canvas.clear(Color::rgb(0xffffff));
        page.paint(canvas, input);
    };
    let mut f = Frame::new();
    let still = Input::default();
    f.render(W, H, 1.0, &text, |c| paint(c, &still));
    g.bench_function("partial/unchanged", |b| {
        b.iter(|| f.render(W, H, 1.0, &text, |c| paint(c, &still)))
    });
    // The pointer moves between two toolbar buttons: two of them change.
    let over = |x: f32| Input { mouse: Some(Point::new(x, 30.0)), ..Input::default() };
    let (a, b2) = (over(40.0), over(160.0));
    let mut flip = false;
    g.bench_function("partial/hover", |b| {
        b.iter(|| {
            flip = !flip;
            let input = if flip { &a } else { &b2 };
            f.render(W, H, 1.0, &text, |c| paint(c, input))
        })
    });
    g.finish();
}

criterion_group!(benches, charts, tables, editors, dashboard);
criterion_main!(benches);
