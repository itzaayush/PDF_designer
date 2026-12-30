//! Align and Distribute for the objects selected together in Edit.

use egui::{Rect, Vec2, vec2};
use pdfcraft_engine::Arrangement;

/// A way to arrange the selected objects, as seen on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arrange {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    /// Equal gaps from left to right.
    Across,
    /// Equal gaps from top to bottom.
    Down,
}

impl Arrange {
    /// The commands that arrange, in the order they are shown.
    pub(crate) const ALL: [(&'static str, Arrange); 8] = [
        ("object.align_left", Arrange::Left),
        ("object.align_center", Arrange::Center),
        ("object.align_right", Arrange::Right),
        ("object.align_top", Arrange::Top),
        ("object.align_middle", Arrange::Middle),
        ("object.align_bottom", Arrange::Bottom),
        ("object.distribute_across", Arrange::Across),
        ("object.distribute_down", Arrange::Down),
    ];

    pub(crate) fn of_command(id: &str) -> Option<Self> {
        Self::ALL.iter().find(|(command, _)| *command == id).map(|(_, how)| *how)
    }

    /// How many objects it takes for this to do anything.
    pub(crate) fn least(self) -> usize {
        if self.spreads() { 3 } else { 2 }
    }

    pub(crate) fn step(self) -> Arrangement {
        if self.spreads() { Arrangement::Distribute } else { Arrangement::Align }
    }

    fn spreads(self) -> bool {
        matches!(self, Arrange::Across | Arrange::Down)
    }

    /// How far each of `rects` moves, on the screen.
    pub(crate) fn offsets(self, rects: &[Rect]) -> Vec<Vec2> {
        let all = rects.iter().fold(Rect::NOTHING, |all, r| all.union(*r));
        match self {
            Arrange::Left => rects.iter().map(|r| vec2(all.left() - r.left(), 0.0)).collect(),
            Arrange::Center => rects.iter().map(|r| vec2(all.center().x - r.center().x, 0.0)).collect(),
            Arrange::Right => rects.iter().map(|r| vec2(all.right() - r.right(), 0.0)).collect(),
            Arrange::Top => rects.iter().map(|r| vec2(0.0, all.top() - r.top())).collect(),
            Arrange::Middle => rects.iter().map(|r| vec2(0.0, all.center().y - r.center().y)).collect(),
            Arrange::Bottom => rects.iter().map(|r| vec2(0.0, all.bottom() - r.bottom())).collect(),
            Arrange::Across => spread(rects.iter().map(|r| (r.left(), r.width()))).into_iter().map(|by| vec2(by, 0.0)).collect(),
            Arrange::Down => spread(rects.iter().map(|r| (r.top(), r.height()))).into_iter().map(|by| vec2(0.0, by)).collect(),
        }
    }
}

/// How far each span of (start, length) moves so that the gaps between them are equal and the outer two stay.
fn spread(spans: impl Iterator<Item = (f32, f32)>) -> Vec<f32> {
    let spans: Vec<(f32, f32)> = spans.collect();
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|a, b| spans[*a].0.total_cmp(&spans[*b].0));
    let start = spans.iter().map(|s| s.0).fold(f32::INFINITY, f32::min);
    let end = spans.iter().map(|s| s.0 + s.1).fold(f32::NEG_INFINITY, f32::max);
    let filled: f32 = spans.iter().map(|s| s.1).sum();
    let gap = (end - start - filled) / spans.len().saturating_sub(1).max(1) as f32;
    let mut moves = vec![0.0; spans.len()];
    let mut at = start;
    for index in order {
        moves[index] = at - spans[index].0;
        at += spans[index].1 + gap;
    }
    moves
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn boxes() -> [Rect; 3] {
        [
            Rect::from_min_size(pos2(10.0, 100.0), vec2(40.0, 20.0)),
            Rect::from_min_size(pos2(200.0, 10.0), vec2(20.0, 10.0)),
            Rect::from_min_size(pos2(60.0, 40.0), vec2(80.0, 30.0)),
        ]
    }

    fn arranged(how: Arrange) -> Vec<Rect> {
        let boxes = boxes();
        let offsets = how.offsets(&boxes);
        assert_eq!(offsets.len(), boxes.len());
        boxes.iter().zip(offsets).map(|(r, by)| r.translate(by)).collect()
    }

    #[test]
    fn aligning_brings_one_edge_or_the_middle_together() {
        let all = |how, place: fn(&Rect) -> f32, at: f32| {
            let places: Vec<f32> = arranged(how).iter().map(place).collect();
            assert!(places.iter().all(|p| (p - at).abs() < 1e-3), "{how:?}: {places:?}, not {at}");
        };
        all(Arrange::Left, |r| r.left(), 10.0);
        all(Arrange::Right, |r| r.right(), 220.0);
        all(Arrange::Center, |r| r.center().x, 115.0);
        all(Arrange::Top, |r| r.top(), 10.0);
        all(Arrange::Bottom, |r| r.bottom(), 120.0);
        all(Arrange::Middle, |r| r.center().y, 65.0);
    }

    #[test]
    fn aligning_moves_along_one_axis_only() {
        for how in [Arrange::Left, Arrange::Center, Arrange::Right, Arrange::Across] {
            assert!(how.offsets(&boxes()).iter().all(|by| by.y == 0.0), "{how:?}");
        }
        for how in [Arrange::Top, Arrange::Middle, Arrange::Bottom, Arrange::Down] {
            assert!(how.offsets(&boxes()).iter().all(|by| by.x == 0.0), "{how:?}");
        }
    }

    #[test]
    fn distributing_makes_the_gaps_equal_and_leaves_the_outer_ones() {
        let across = arranged(Arrange::Across);
        // In the order they stand: the first box, the third, the second.
        assert_eq!((across[0].left(), across[1].right()), (10.0, 220.0));
        assert!(((across[2].left() - across[0].right()) - (across[1].left() - across[2].right())).abs() < 1e-3, "{across:?}");
        let down = arranged(Arrange::Down);
        assert_eq!((down[1].top(), down[0].bottom()), (10.0, 120.0));
        assert!(((down[2].top() - down[1].bottom()) - (down[0].top() - down[2].bottom())).abs() < 1e-3, "{down:?}");
    }

    #[test]
    fn every_command_arranges() {
        for (id, how) in Arrange::ALL {
            assert_eq!(Arrange::of_command(id), Some(how));
            assert!(pdfcraft_engine::commands::command(id).is_some(), "{id}");
        }
        assert_eq!(Arrange::of_command("edit.copy"), None);
    }
}
