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

    g.finish();
}

fn images(c: &mut Criterion) {
    let text = font();
    let mut buf = buffer(W, H);
    let image = Bitmap::from_fn(512, 512, |x, y| {
        Color::rgb(((x as u32 & 0xff) << 16) | ((y as u32 & 0xff) << 8) | 0x80)
    });
    let mut g = c.benchmark_group("draw_image");
    g.sample_size(20);

    for (name, size, smooth) in [
        ("1to1_nearest", 512.0, false),
        ("1to1_smooth", 512.0, true),
        ("upscale_smooth", 1024.0, true),
        ("downscale_smooth", 128.0, true),
    ] {
        let style = ImageStyle {
            smooth,
            ..ImageStyle::default()
        };
        let dest = Rect::new(Point::new(10.0, 10.0), Size::new(size, size));
        g.throughput(Throughput::Elements((size * size) as u64));
        g.bench_function(BenchmarkId::from_parameter(name), |b| {
            b.iter(|| {
                let mut canvas = Canvas::new(&mut buf, W, H, 1.0, &text);
                canvas.draw_image(&image, dest, style);
            })
        });
    }

    let rounded = ImageStyle {
        radius: 24.0,
        ..ImageStyle::default()
    };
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
