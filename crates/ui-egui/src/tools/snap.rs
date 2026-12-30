//! Lining things up while they are dragged: with the edges and centres of the other items on the page, and with the
//! middle of the page.

/// A line that a dragged item lines up with, to draw while it does: `at` on its own axis, `from` one end `to` the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Guide {
    /// A vertical line, which lines up left edges, right edges or centres.
    pub(crate) vertical: bool,
    pub(crate) at: f64,
    pub(crate) from: f64,
    pub(crate) to: f64,
}

/// A place on one axis to line up with, and how far the item it belongs to reaches on the other.
#[derive(Clone, Copy, Debug)]
struct Stop {
    at: f64,
    from: f64,
    to: f64,
}

/// Everything on a page that a dragged item can line up with, sorted once when the drag starts.
#[derive(Clone, Debug, Default)]
pub(crate) struct Stops([Vec<Stop>; 2]);

/// Places closer than this are one line.
const SAME: f64 = 0.01;

impl Stops {
    /// `items` stay where they are; `page` is the page. Rectangles are left, bottom, right, top.
    pub(crate) fn new(items: impl IntoIterator<Item = [f64; 4]>, page: [f64; 4]) -> Self {
        let middle = |r: [f64; 4], axis: usize| (r[axis] + r[axis + 2]) / 2.0;
        let mut stops = [0, 1].map(|axis| vec![Stop { at: middle(page, axis), from: page[1 - axis], to: page[3 - axis] }]);
        for item in items {
            for (axis, stops) in stops.iter_mut().enumerate() {
                let (from, to) = (item[1 - axis], item[3 - axis]);
                stops.extend([item[axis], middle(item, axis), item[axis + 2]].map(|at| Stop { at, from, to }));
            }
        }
        for stops in &mut stops {
            stops.sort_by(|a, b| a.at.total_cmp(&b.at));
        }
        Self(stops)
    }

    /// The offset nearest to `offset` that lines `moving` up with something no further than `reach` away, on each
    /// axis by itself, and the lines it then sits on. Without anything near, `offset` as it is.
    pub(crate) fn snap(&self, moving: [f64; 4], offset: [f64; 2], reach: f64) -> ([f64; 2], Vec<Guide>) {
        let anchors = |axis: usize, by: f64| {
            let (low, high) = (moving[axis] + by, moving[axis + 2] + by);
            [low, (low + high) / 2.0, high]
        };
        let mut snapped = offset;
        let mut found = [false; 2];
        for (axis, stops) in self.0.iter().enumerate() {
            let gaps = anchors(axis, offset[axis]).into_iter().filter_map(|at| Some(nearest(stops, at)? - at));
            if let Some(gap) = gaps.filter(|gap| gap.abs() <= reach).min_by(|a, b| a.abs().total_cmp(&b.abs())) {
                snapped[axis] += gap;
                found[axis] = true;
            }
        }
        let mut guides: Vec<Guide> = Vec::new();
        for (axis, stops) in self.0.iter().enumerate().filter(|(axis, _)| found[*axis]) {
            let side = 1 - axis;
            let (low, high) = (moving[side] + snapped[side], moving[side + 2] + snapped[side]);
            for at in anchors(axis, snapped[axis]) {
                let first = stops.partition_point(|s| s.at < at - SAME);
                let on: Vec<&Stop> = stops[first..].iter().take_while(|s| s.at <= at + SAME).collect();
                let Some(stop) = on.first() else { continue };
                let guide = Guide {
                    vertical: axis == 0,
                    at: stop.at,
                    from: on.iter().map(|s| s.from).fold(low, f64::min),
                    to: on.iter().map(|s| s.to).fold(high, f64::max),
                };
                if !guides.contains(&guide) {
                    guides.push(guide);
                }
            }
        }
        (snapped, guides)
    }
}

/// The place in `stops`, which are sorted, that is closest to `at`.
fn nearest(stops: &[Stop], at: f64) -> Option<f64> {
    let next = stops.partition_point(|s| s.at < at);
    let around = [next.checked_sub(1), Some(next)].into_iter().flatten().filter_map(|i| stops.get(i));
    around.map(|s| s.at).min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: [f64; 4] = [0.0, 0.0, 600.0, 800.0];

    fn near(a: [f64; 2], b: [f64; 2]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9)
    }

    #[test]
    fn an_edge_snaps_to_an_edge_and_shows_the_line_between_the_two() {
        let stops = Stops::new([[100.0, 500.0, 180.0, 540.0]], PAGE);
        let (offset, guides) = stops.snap([40.0, 100.0, 110.0, 130.0], [57.0, 3.0], 4.0);
        assert!(near(offset, [60.0, 3.0]), "{offset:?}");
        assert_eq!(guides, [Guide { vertical: true, at: 100.0, from: 103.0, to: 540.0 }]);
    }

    #[test]
    fn centres_and_far_edges_line_up_too() {
        let stops = Stops::new([[100.0, 500.0, 180.0, 540.0]], PAGE);
        // Its middle (75) comes near the other's middle (140).
        let (offset, guides) = stops.snap([50.0, 100.0, 100.0, 130.0], [66.0, 0.0], 3.0);
        assert!(near(offset, [65.0, 0.0]) && guides.len() == 1 && guides[0].at == 140.0, "{offset:?} {guides:?}");
        // Its right edge comes near the other's right edge.
        let (offset, _) = stops.snap([0.0, 100.0, 10.0, 130.0], [168.5, 0.0], 3.0);
        assert!(near(offset, [170.0, 0.0]), "{offset:?}");
    }

    #[test]
    fn the_nearest_line_wins_and_each_axis_snaps_by_itself() {
        let stops = Stops::new([[100.0, 500.0, 180.0, 540.0], [103.0, 200.0, 300.0, 240.0]], PAGE);
        let (offset, guides) = stops.snap([0.0, 0.0, 33.0, 17.0], [102.0, 238.0], 5.0);
        assert!(near(offset, [103.0, 240.0]), "{offset:?}");
        assert_eq!(guides.iter().filter(|g| g.vertical).count(), 1);
        assert_eq!(guides.iter().filter(|g| !g.vertical).count(), 1);
    }

    #[test]
    fn nothing_near_leaves_the_drag_alone() {
        let stops = Stops::new([[100.0, 500.0, 180.0, 540.0]], PAGE);
        assert_eq!(stops.snap([0.0, 0.0, 10.0, 10.0], [50.0, 50.0], 4.0), ([50.0, 50.0], Vec::new()));
        assert_eq!(Stops::default().snap([0.0, 0.0, 10.0, 10.0], [5.0, 5.0], 4.0), ([5.0, 5.0], Vec::new()));
    }

    #[test]
    fn the_middle_of_the_page_is_a_line_as_well() {
        let (offset, guides) = Stops::new([], PAGE).snap([0.0, 0.0, 100.0, 20.0], [248.0, 0.0], 4.0);
        assert!(near(offset, [250.0, 0.0]), "{offset:?}");
        assert_eq!(guides, [Guide { vertical: true, at: 300.0, from: 0.0, to: 800.0 }]);
    }

    /// A row of items under each other is one line, not one per item.
    #[test]
    fn items_on_one_line_share_a_guide() {
        let column = [[100.0, 500.0, 180.0, 540.0], [100.0, 300.0, 150.0, 330.0], [100.0, 700.0, 190.0, 710.0]];
        let (_, guides) = Stops::new(column, PAGE).snap([0.0, 100.0, 70.0, 130.0], [101.0, 0.0], 4.0);
        assert_eq!(guides, [Guide { vertical: true, at: 100.0, from: 100.0, to: 710.0 }]);
    }

    #[test]
    fn a_crowded_page_is_quick() {
        let items: Vec<_> = (0..10_000)
            .map(|n| {
                let x = f64::from(n % 100) * 6.0;
                let y = f64::from(n / 100) * 8.0;
                [x, y, x + 5.0, y + 7.0]
            })
            .collect();
        let stops = Stops::new(items, PAGE);
        let start = std::time::Instant::now();
        for n in 0..1_000 {
            let _ = stops.snap([0.0, 0.0, 30.0, 10.0], [f64::from(n) * 0.5, f64::from(n) * 0.7], 4.0);
        }
        assert!(start.elapsed().as_millis() < 1_000, "{:?} for 1000 moves", start.elapsed());
    }
}
