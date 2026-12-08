//! Font work: measuring, glyph rasterization (cold and cached), drawing text.

mod common;

use common::{buffer, font, font_bytes, H, LOREM, W};
use criterion::{criterion_group, criterion_main, BatchSize, BenchmarkId, Criterion, Throughput};
use limitless_ui::prelude::*;

fn measure(c: &mut Criterion) {
    let text = font();
    let paragraph = LOREM.repeat(10);
    let mut g = c.benchmark_group("measure");
    for (name, s) in [("word", "Settings"), ("sentence", LOREM), ("paragraph", paragraph.as_str())] {
        g.throughput(Throughput::Bytes(s.len() as u64));
        g.bench_function(BenchmarkId::from_parameter(name), |b| {
            b.iter(|| text.measure(std::hint::black_box(s), 14.0))
        });
    }
    g.finish();
}

fn glyphs(c: &mut Criterion) {
    let bytes = font_bytes();
    let chars: Vec<char> = (' '..='~').collect();
    let mut g = c.benchmark_group("glyph");
    g.throughput(Throughput::Elements(chars.len() as u64));

    for px in [12.0f32, 14.0, 32.0] {
        // Fresh font each time: every glyph is rasterized.
        g.bench_function(BenchmarkId::new("cold_ascii", px), |b| {
            b.iter_batched(
                || Text::from_bytes(bytes.clone()).unwrap(),
                |text| {
                    for &ch in &chars {
                        std::hint::black_box(text.glyph(ch, px));
                    }
                    text
                },
                BatchSize::SmallInput,
            )
        });
    }

    // Same font: every glyph comes from the cache.
    let text = Text::from_bytes(bytes).unwrap();
    for &ch in &chars {
        text.glyph(ch, 14.0);
    }
    g.bench_function(BenchmarkId::new("cached_ascii", 14.0), |b| {
        b.iter(|| {
            for &ch in &chars {
                std::hint::black_box(text.glyph(ch, 14.0));
            }
        })
    });
    g.finish();
}

fn draw(c: &mut Criterion) {
    let text = font();
    let mut buf = buffer(W, H);
    let mut g = c.benchmark_group("draw_text");

    let line_h = text.line_height(14.0);
    let rows = (H as f32 / line_h) as usize;
    g.throughput(Throughput::Bytes((LOREM.len() * rows) as u64));
    g.bench_function("full_screen_14px", |b| {
        b.iter(|| {
            let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
            for i in 0..rows {
                canvas.draw_text(LOREM, Point::new(4.0, i as f32 * line_h), 14.0, Color::rgb(0x111111));
            }
        })
    });

    g.throughput(Throughput::Bytes(LOREM.len() as u64));
    for px in [12.0f32, 24.0, 48.0] {
        g.bench_function(BenchmarkId::new("one_line", px), |b| {
            b.iter(|| {
                let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
                canvas.draw_text(LOREM, Point::new(4.0, 100.0), px, Color::rgb(0x111111));
            })
        });
    }
    g.finish();
}

criterion_group!(benches, measure, glyphs, draw);
criterion_main!(benches);
