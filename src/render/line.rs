//! A line of text as laid out: its glyphs from left to right, and where
//! each character (or `cluster` of them) is, for the caret, selections and
//! clicks.

use std::ops::Range;

use crate::render::text::Piece;

/// One glyph or emoji of a `Line`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placed {
    pub(crate) piece: Piece,
    /// Byte the characters it stands for start at.
    pub(crate) at: usize,
    /// The pen, from the line's left end and up from the baseline.
    pub(crate) x: f32,
    pub(crate) y: f32,
}

/// Where a cluster of a line is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    /// The byte it starts at.
    pub(crate) at: usize,
    /// Its left edge and width.
    pub(crate) x: f32,
    pub(crate) w: f32,
    /// It reads from right to left.
    pub(crate) rtl: bool,
}

/// A line laid out by `Text::line`. Lengths are in font sizes.
#[derive(Debug, Default)]
pub(crate) struct Line {
    pub(crate) glyphs: Vec<Placed>,
    /// In the order of the text.
    pub(crate) spots: Vec<Spot>,
    pub(crate) width: f32,
}

impl Line {
    /// Add `pieces` (with their widths) at the right end, for the cluster at
    /// byte `at`.
    pub(crate) fn push(&mut self, at: usize, pieces: impl IntoIterator<Item = (Piece, f32)>, rtl: bool) {
        let from = self.width;
        for (piece, w) in pieces {
            self.glyphs.push(Placed { piece, at, x: self.width, y: 0.0 });
            self.width += w;
        }
        self.spots.push(Spot { at, x: from, w: self.width - from, rtl });
    }

    /// About how many bytes it takes.
    pub(crate) fn size(&self) -> usize {
        self.glyphs.len() * size_of::<Placed>() + self.spots.len() * size_of::<Spot>() + 128
    }
}

/// Which of its two neighbors the caret stands beside. Where left-to-right
/// and right-to-left text meet, they are at different places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Beside {
    /// The character before it in the text, e.g. the one just typed.
    #[default]
    Previous,
    Next,
}

/// Where the caret can be in a line, and what is selected between two
/// places. In logical pixels.
#[derive(Debug, Default)]
pub(crate) struct Stops {
    /// Each cluster's byte and the edge of it where reading starts (its
    /// left one, mostly), then the line's end.
    pub(crate) list: Vec<(usize, f32)>,
    /// The clusters, if any of them reads from right to left. Without them
    /// `list` says it all.
    spots: Vec<Spot>,
    pub(crate) width: f32,
    /// The line as a whole reads from right to left.
    pub(crate) rtl: bool,
}

impl Stops {
    /// Of a line that goes from left to right.
    pub(crate) fn plain(list: Vec<(usize, f32)>) -> Self {
        let width = list.last().map_or(0.0, |s| s.1);
        Stops { list, spots: Vec::new(), width, rtl: false }
    }

    /// Of a line with these clusters (in the order of the text), up to byte
    /// `end`.
    pub(crate) fn new(spots: Vec<Spot>, end: usize, width: f32, rtl: bool) -> Self {
        let start = |s: &Spot| if s.rtl { s.x + s.w } else { s.x };
        let last = spots.last().map_or(0.0, |s| if s.rtl { s.x } else { s.x + s.w });
        let mut list = Vec::with_capacity(spots.len() + 1);
        list.extend(spots.iter().map(|s| (s.at, start(s))));
        list.push((end, last));
        let spots = if rtl || spots.iter().any(|s| s.rtl) { spots } else { Vec::new() };
        Stops { list, spots, width, rtl }
    }

    /// Whether all of it goes from left to right.
    pub(crate) fn is_ltr(&self) -> bool {
        self.spots.is_empty() && !self.rtl
    }

    pub(crate) fn start(&self) -> usize {
        self.list.first().map_or(0, |s| s.0)
    }

    pub(crate) fn end(&self) -> usize {
        self.list.last().map_or(0, |s| s.0)
    }

    /// Move everything `dx` to the right.
    pub(crate) fn shift(&mut self, dx: f32) {
        self.list.iter_mut().for_each(|s| s.1 += dx);
        self.spots.iter_mut().for_each(|s| s.x += dx);
    }

    /// Forget what is at byte `end` and after it.
    pub(crate) fn truncate(&mut self, end: usize) {
        let keep = self.list.partition_point(|s| s.0 < end);
        if keep == self.list.len() {
            return;
        }
        if self.spots.is_empty() {
            self.list.truncate(keep + 1);
        } else {
            self.spots.truncate(keep);
            let last = self.spots.last().map(|s| if s.rtl { s.x } else { s.x + s.w });
            self.list.truncate(keep);
            self.list.push((end, last.unwrap_or(0.0)));
        }
    }

    /// Every cluster: its byte, left edge and right edge.
    pub(crate) fn cells(&self) -> impl Iterator<Item = (usize, f32, f32)> + '_ {
        let ltr = if self.spots.is_empty() { &self.list[..] } else { &[] };
        let ltr = ltr.windows(2).map(|p| (p[0].0, p[0].1, p[1].1));
        ltr.chain(self.spots.iter().map(|s| (s.at, s.x, s.x + s.w)))
    }

    /// The byte after `spots[i]`.
    fn after(&self, i: usize) -> usize {
        self.list[i + 1].0
    }

    /// x of the caret at byte `at` (clamped into the line).
    pub(crate) fn x_of(&self, at: usize, side: Beside) -> f32 {
        let i = match self.list.binary_search_by_key(&at, |s| s.0) {
            Ok(i) => i,
            Err(i) => return self.list.get(i.min(self.list.len().saturating_sub(1))).map_or(0.0, |s| s.1),
        };
        match i.checked_sub(1).and_then(|before| self.spots.get(before)) {
            Some(s) if side == Beside::Previous => {
                if s.rtl {
                    s.x
                } else {
                    s.x + s.w
                }
            }
            _ => self.list[i].1,
        }
    }

    /// The caret position nearest to `x`; not the line's end unless `end`.
    pub(crate) fn at(&self, x: f32, end: bool) -> Option<(usize, Beside)> {
        if self.spots.is_empty() {
            let list = if end { &self.list[..] } else { &self.list[..self.list.len().saturating_sub(1)] };
            let nearest = list.iter().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))?;
            return Some((nearest.0, Beside::Next));
        }
        let edges = self.spots.iter().enumerate().flat_map(|(i, s)| {
            let (first, last) = ((s.at, Beside::Next), (self.after(i), Beside::Previous));
            let (left, right) = if s.rtl { (last, first) } else { (first, last) };
            // At the same distance, the character pointed at wins.
            let beside = !(s.x <= x && x <= s.x + s.w);
            [(left, (s.x - x).abs(), beside), (right, (s.x + s.w - x).abs(), beside)]
        });
        edges
            .filter(|e| end || e.0 .0 != self.end())
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.2.cmp(&b.2)))
            .map(|e| e.0)
    }

    /// The caret at `at` moved past one character to the left or right on
    /// screen. `None` at that end of the line.
    pub(crate) fn step(&self, at: usize, side: Beside, right: bool) -> Option<(usize, Beside)> {
        if self.spots.is_empty() {
            let i = self.list.partition_point(|s| s.0 < at);
            let to = if right { i + 1 } else { i.checked_sub(1)? };
            return self.list.get(to).map(|s| (s.0, Beside::Previous));
        }
        let mut order: Vec<usize> = (0..self.spots.len()).collect();
        order.sort_by(|&a, &b| self.spots[a].x.total_cmp(&self.spots[b].x));
        // The cluster the caret touches, and whether at its right edge.
        let next = self.list.partition_point(|s| s.0 < at);
        let (touched, at_right) = match (side, next) {
            (Beside::Previous, 1..) => (next - 1, !self.spots[next - 1].rtl),
            _ if next < self.spots.len() => (next, self.spots[next].rtl),
            _ => (next.checked_sub(1)?, !self.spots[next - 1].rtl),
        };
        let gap = order.iter().position(|&i| i == touched)? + usize::from(at_right);
        let passed = if right { *order.get(gap)? } else { order[gap.checked_sub(1)?] };
        // Beside the one passed, at its far edge.
        Some(if right == self.spots[passed].rtl {
            (self.spots[passed].at, Beside::Next)
        } else {
            (self.after(passed), Beside::Previous)
        })
    }

    /// Where bytes `range` are, as left and right edges: one stretch, or
    /// several in text of both directions.
    pub(crate) fn bands(&self, range: Range<usize>) -> Vec<(f32, f32)> {
        if self.spots.is_empty() {
            let (a, b) = (self.x_of(range.start, Beside::Next), self.x_of(range.end, Beside::Next));
            return if b > a { vec![(a, b)] } else { Vec::new() };
        }
        let within = self.spots.iter().filter(|s| range.contains(&s.at) && s.w > 0.0);
        let mut bands: Vec<(f32, f32)> = within.map(|s| (s.x, s.x + s.w)).collect();
        bands.sort_by(|a, b| a.0.total_cmp(&b.0));
        bands.dedup_by(|b, a| {
            let touch = b.0 <= a.1 + 0.01;
            if touch {
                a.1 = a.1.max(b.1);
            }
            touch
        });
        bands
    }

    /// The left end of bytes `range`.
    pub(crate) fn left(&self, range: Range<usize>) -> f32 {
        let at = range.start;
        self.bands(range).first().map_or_else(|| self.x_of(at, Beside::Next), |b| b.0)
    }

    /// Each cluster's byte with how far into the line it is, reading it from
    /// its start; then the end.
    pub(crate) fn flow(&self) -> Vec<(usize, f32)> {
        if self.spots.is_empty() {
            return self.list.clone();
        }
        let mut x = 0.0;
        let mut flow = Vec::with_capacity(self.list.len());
        for s in &self.spots {
            flow.push((s.at, x));
            x += s.w;
        }
        flow.push((self.end(), x));
        flow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "ab CD e", where the capitals read from right to left: on screen
    /// "ab DC e". Each character is 10 wide.
    fn mixed() -> Stops {
        let x = [0.0, 10.0, 20.0, 40.0, 30.0, 50.0, 60.0];
        let spot = |(at, &x): (usize, &f32)| Spot { at, x, w: 10.0, rtl: at == 3 || at == 4 };
        Stops::new(x.iter().enumerate().map(spot).collect(), 7, 70.0, false)
    }

    #[test]
    fn arrows_move_as_seen() {
        let stops = mixed();
        let walk = |mut at: (usize, Beside), right: bool| {
            let mut xs = vec![stops.x_of(at.0, at.1)];
            while let Some(to) = stops.step(at.0, at.1, right) {
                at = to;
                xs.push(stops.x_of(at.0, at.1));
            }
            xs
        };
        let all = [0.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0];
        assert_eq!(walk((0, Beside::Previous), true), all);
        assert_eq!(walk((7, Beside::Previous), false), all.iter().rev().copied().collect::<Vec<_>>());
    }

    #[test]
    fn places_and_bytes_match() {
        let stops = mixed();
        for x in 0..=7 {
            let x = x as f32 * 10.0;
            let (at, side) = stops.at(x, true).unwrap();
            assert_eq!(stops.x_of(at, side), x);
            // A little to the left or right is the same place.
            for near in [x - 3.0, x + 3.0] {
                let (at, side) = stops.at(near, true).unwrap();
                assert_eq!(stops.x_of(at, side), x);
            }
        }
        assert_eq!(stops.at(100.0, false).unwrap().0, 6, "the end is the next row's");
        // Where the directions meet, the caret stays beside what was typed.
        assert_eq!((stops.x_of(3, Beside::Previous), stops.x_of(3, Beside::Next)), (30.0, 50.0));
        assert_eq!((stops.x_of(5, Beside::Previous), stops.x_of(5, Beside::Next)), (30.0, 50.0));
    }

    #[test]
    fn a_selection_can_be_in_two_parts() {
        let stops = mixed();
        assert_eq!(stops.bands(0..7), [(0.0, 70.0)]);
        assert_eq!(stops.bands(1..4), [(10.0, 30.0), (40.0, 50.0)]);
        assert_eq!(stops.bands(3..5), [(30.0, 50.0)]);
        assert!(stops.bands(2..2).is_empty());
        assert_eq!(stops.left(3..5), 30.0);
        assert_eq!(stops.flow().iter().map(|s| s.1).collect::<Vec<_>>()[3..6], [30.0, 40.0, 50.0]);
    }

    #[test]
    fn plain_lines_need_only_the_list() {
        let mut stops = Stops::plain(vec![(0, 0.0), (1, 5.0), (3, 12.0)]);
        assert_eq!(stops.at(6.0, true), Some((1, Beside::Next)));
        assert_eq!(stops.at(20.0, false), Some((1, Beside::Next)));
        assert_eq!(
            (stops.step(1, Beside::Previous, true), stops.step(0, Beside::Previous, false)),
            (Some((3, Beside::Previous)), None)
        );
        assert_eq!(stops.bands(0..3), [(0.0, 12.0)]);
        assert_eq!(stops.cells().collect::<Vec<_>>(), [(0, 0.0, 5.0), (1, 5.0, 12.0)]);
        stops.truncate(1);
        assert_eq!(stops.list, [(0, 0.0), (1, 5.0)]);
    }
}
