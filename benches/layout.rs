//! Layout only (no painting) of large widget trees.

mod common;

use common::{font, lay_out, H, W};
use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use limitless_ui::prelude::*;

fn stack_of_labels(n: usize) -> Stack {
    let stack = Stack::vertical().spacing(4.0).padding(8.0);
    for i in 0..n {
        stack.add(&Label::new(format!("Row {i}: some label text")));
    }
    stack
}

/// `depth` levels of alternating horizontal/vertical stacks, `fan` children each.
fn nested(depth: usize, fan: usize) -> Stack {
    fn build(level: usize, depth: usize, fan: usize) -> Stack {
        let stack = if level % 2 == 0 {
            Stack::vertical()
        } else {
            Stack::horizontal()
        }
        .spacing(2.0)
        .padding(2.0);
        for i in 0..fan {
            if level + 1 == depth {
                stack.add(&Label::new(format!("{level}.{i}")));
            } else {
                stack.add(&build(level + 1, depth, fan));
            }
        }
        stack
    }
    build(0, depth, fan)
}

fn stacks(c: &mut Criterion) {
    let text = font();
    let mut g = c.benchmark_group("stack");
    for n in [100usize, 1000] {
        let root = stack_of_labels(n);
        g.throughput(Throughput::Elements(n as u64));
        g.bench_function(BenchmarkId::new("labels", n), |b| {
            b.iter(|| lay_out(&root, &text, W, H))
        });
    }
    // 4^5 = 1024 leaves.
    let root = nested(5, 4);
    g.throughput(Throughput::Elements(1024));
    g.bench_function("nested_depth5_fan4", |b| b.iter(|| lay_out(&root, &text, W, H)));
    g.finish();
}

fn grids(c: &mut Criterion) {
    let text = font();
    let mut g = c.benchmark_group("grid");
    for (cols, n) in [(10usize, 500usize), (20, 2000)] {
        let grid = Grid::new(cols).spacing(4.0).padding(4.0);
        for i in 0..n {
            grid.add(&Label::new(format!("cell {i}")));
        }
        g.throughput(Throughput::Elements(n as u64));
        g.bench_function(BenchmarkId::new(format!("labels_{cols}cols"), n), |b| {
            b.iter(|| lay_out(&grid, &text, W, H))
        });
    }
    g.finish();
}

fn flows(c: &mut Criterion) {
    let text = font();
    let mut g = c.benchmark_group("flow");
    for n in [100usize, 500] {
        let flow = Flow::new().spacing(6.0).padding(6.0);
        for i in 0..n {
            flow.add(&Button::new(format!("Button {i}")));
        }
        g.throughput(Throughput::Elements(n as u64));
        g.bench_function(BenchmarkId::new("buttons", n), |b| {
            b.iter(|| lay_out(&flow, &text, W, H))
        });
    }
    g.finish();
}

fn tables(c: &mut Criterion) {
    let text = font();
    let mut g = c.benchmark_group("table");
    for n in [100usize, 10_000] {
        let rows: Vec<[String; 4]> = (0..n)
            .map(|i| [format!("item {i}"), format!("group {}", i % 7), format!("{}", i * 3), "ok".into()])
            .collect();
        let table = Table::new(["Name", "Group", "Value", "Status"]).rows(rows);
        g.throughput(Throughput::Elements(n as u64));
        g.bench_function(BenchmarkId::new("rows", n), |b| {
            b.iter(|| lay_out(&table, &text, W, H))
        });
    }
    g.finish();
}

criterion_group!(benches, stacks, grids, flows, tables);
criterion_main!(benches);
