//! Raw `Canvas` drawing: the rasterizer under every widget.

mod common;

use common::{buffer, font, Rng, H, W};
use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use limitless_ui::prelude::*;

fn rects(n: usize, seed: u64) -> Vec<(Rect, Color)> {
    let mut rng = Rng::new(seed);
    (0..n)
        .map(|_| {
            let r = Rect::new(
                Point::new(rng.range(0.0, W as f32 - 200.0), rng.range(0.0, H as f32 - 200.0)),
                Size::new(rng.range(10.0, 200.0), rng.range(10.0, 200.0)),
            );
            let c = Color::rgba((rng.next() * 16_777_215.0) as u32, 200);
            (r, c)
        })
        .collect()
}

fn canvas(c: &mut Criterion) {
    let text = font();
    let mut buf = buffer(W, H);
    let mut g = c.benchmark_group("canvas");
    g.sample_size(20);
    g.throughput(Throughput::Elements((W * H) as u64));

    g.bench_function("clear/1920x1080", |b| {
        b.iter(|| {
            let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
            canvas.clear(Color::rgb(0x202020));
        })
    });

    let shapes = rects(1000, 1);
    g.throughput(Throughput::Elements(shapes.len() as u64));
    g.bench_function("fill_rect/1000", |b| {
        b.iter(|| {
            let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
            for (r, col) in &shapes {
                canvas.fill_rect(*r, *col);
            }
        })
    });

    g.bench_function("fill_rounded_rect/1000", |b| {
        b.iter(|| {
            let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
            for (r, col) in &shapes {
                canvas.fill_rounded_rect(*r, 8.0, *col);
            }
        })
    });

    g.bench_function("fill_rect_with_opacity/1000", |b| {
        b.iter(|| {
            let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
            canvas.with_opacity(0.5, |canvas| {
                for (r, col) in &shapes {
                    canvas.fill_rect(*r, *col);
                }
            });
        })
    });

    let mut rng = Rng::new(2);
    let lines: Vec<(Point, Point)> = (0..1000)
        .map(|_| {
            (
                Point::new(rng.range(0.0, W as f32), rng.range(0.0, H as f32)),
                Point::new(rng.range(0.0, W as f32), rng.range(0.0, H as f32)),
            )
        })
        .collect();
    g.bench_function("stroke_line/1000", |b| {
        b.iter(|| {
            let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
            for (a, z) in &lines {
                canvas.stroke_line(*a, *z, 2.0, Color::rgb(0x3366ff));
            }
        })
    });

    let tris: Vec<[Point; 3]> = (0..1000)
        .map(|_| {
            let x = rng.range(0.0, W as f32 - 100.0);
            let y = rng.range(0.0, H as f32 - 100.0);
            [
                Point::new(x, y),
                Point::new(x + rng.range(10.0, 100.0), y + rng.range(0.0, 100.0)),
                Point::new(x + rng.range(0.0, 100.0), y + rng.range(10.0, 100.0)),
            ]
        })
        .collect();
    g.bench_function("fill_triangle/1000", |b| {
        b.iter(|| {
            let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
            for [a, b2, c2] in &tris {
                canvas.fill_triangle(*a, *b2, *c2, Color::rgb(0x33aa55));
            }
        })
    });

    let line: Vec<Point> = (0..1000)
        .map(|i| Point::new(10.0 + i as f32 * 1.9, 500.0 + (i as f32 * 0.05).sin() * 300.0 + rng.range(0.0, 20.0)))
        .collect();
    g.bench_function("stroke_polyline/1000", |b| {
        b.iter(|| {
            let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
            canvas.stroke_polyline(&line, false, Stroke::new(2.0), Color::rgb(0x3366ff));
        })
    });

    let cards: Vec<Rect> = (0..20)
        .map(|i| {
            let at = Point::new(40.0 + (i % 5) as f32 * 370.0, 40.0 + (i / 5) as f32 * 260.0);
            Rect::new(at, Size::new(320.0, 200.0))
        })
        .collect();
    g.throughput(Throughput::Elements(cards.len() as u64));
    g.bench_function("dashed_border/20", |b| {
        b.iter(|| {
            let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
            for r in &cards {
                canvas.stroke_dashed_rounded_rect(*r, 8.0, 1.0, Dash::new(4.0, 3.0), Color::rgb(0x3366ff));
            }
        })
    });
    for (name, shadow) in [
        ("shadow_card/20", Shadow::new(2.0, 8.0, Color::rgba(0x000000, 90))),
        ("shadow_popup/20", Shadow::new(6.0, 20.0, Color::rgba(0x000000, 130))),
    ] {
        g.bench_function(name, |b| {
            b.iter(|| {
                let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
                for r in &cards {
                    canvas.draw_shadow(*r, 8.0, shadow);
                }
            })
        });
    }

    g.finish();
}

fn images(c: &mut Criterion) {
    let text = font();
    let mut buf = buffer(W, H);
    let image =
        Bitmap::from_fn(512, 512, |x, y| Color::rgb(((x as u32 & 0xff) << 16) | ((y as u32 & 0xff) << 8) | 0x80));
    let mut g = c.benchmark_group("draw_image");
    g.sample_size(20);

    for (name, size, smooth) in [
        ("1to1_nearest", 512.0, false),
        ("1to1_smooth", 512.0, true),
        ("upscale_smooth", 1024.0, true),
        ("downscale_smooth", 128.0, true),
    ] {
        let style = ImageStyle { smooth, ..ImageStyle::default() };
        let dest = Rect::new(Point::new(10.0, 10.0), Size::new(size, size));
        g.throughput(Throughput::Elements((size * size) as u64));
        g.bench_function(BenchmarkId::from_parameter(name), |b| {
            b.iter(|| {
                let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
                canvas.draw_image(&image, dest, style);
            })
        });
    }

    let rounded = ImageStyle { radius: 24.0, ..ImageStyle::default() };
    let dest = Rect::new(Point::new(10.0, 10.0), Size::new(512.0, 512.0));
    g.bench_function(BenchmarkId::from_parameter("rounded_clip"), |b| {
        b.iter(|| {
            let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
            canvas.draw_image(&image, dest, rounded);
        })
    });

    g.finish();
}

fn hidpi(c: &mut Criterion) {
    let text = font();
    let shapes = rects(200, 3);
    let mut g = c.benchmark_group("scale");
    g.sample_size(10);
    for scale in [1.0f32, 1.5, 2.0] {
        let (w, h) = ((W as f32 * scale) as usize, (H as f32 * scale) as usize);
        let mut buf = buffer(w, h);
        g.bench_function(BenchmarkId::new("rounded_rects_200", scale), |b| {
            b.iter(|| {
                let mut canvas = Canvas::new(&mut buf, w, h, scale, &text);
                for (r, col) in &shapes {
                    canvas.fill_rounded_rect(*r, 8.0, *col);
                }
            })
        });
    }
    g.finish();
}

criterion_group!(benches, canvas, images, hidpi);
criterion_main!(benches);
