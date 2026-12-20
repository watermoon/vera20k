//! Navigation is local presentation state. No commands are sent to units.
pub type BoxPx = [i32; 4];
pub type Point = (i32, i32);
pub const WAYPOINTS: [i32; 3] = [64, 23, 54];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    Focus(usize),
    Return((f32, f32)),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Tour {
    next: Option<usize>,
    home: Option<(f32, f32)>,
    last: Option<(f32, f32)>,
    until: u64,
}
impl Tour {
    pub fn start(&mut self, id: usize) {
        *self = Self {
            next: Some(id),
            ..Self::default()
        };
    }
    pub fn cancel(&mut self) {
        *self = Self::default();
    }
    pub fn arrived(&mut self, position: (f32, f32)) {
        self.last = Some(position);
    }
    pub fn step(&mut self, now: u64, position: (f32, f32)) -> Option<Move> {
        if let Some((x, y)) = self.last
            && ((x - position.0).abs() > 0.5 || (y - position.1).abs() > 0.5)
        {
            self.cancel();
        }
        if now < self.until {
            return None;
        }
        if let Some(id) = self.next {
            self.home.get_or_insert(position);
            self.next = (id == 0).then_some(1);
            self.until = now.saturating_add(2000);
            return Some(Move::Focus(id));
        }
        let home = self.home?;
        self.cancel();
        Some(Move::Return(home))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub coord: [i32; 3],
    mask: u32,
}
impl Area {
    pub fn cell(&self) -> (i16, i16) {
        ((self.coord[0] / 256) as i16, (self.coord[1] / 256) as i16)
    }
    pub fn read(coord: [i32; 3], radius: i16, mut tagged: impl FnMut(i16, i16) -> bool) -> Self {
        let mut area = Self { coord, mask: 0 };
        let (x, y) = area.cell();
        for dx in -radius..=radius {
            for dy in -radius..=radius {
                if tagged(x + dx, y + dy) {
                    area.mask |= Self::bit(dx, dy);
                }
            }
        }
        area
    }
    fn bit(dx: i16, dy: i16) -> u32 {
        if dx.abs() > 2 || dy.abs() > 2 {
            return 0;
        }
        1 << ((dy + 2) * 5 + dx + 2)
    }
    pub fn contains(&self, x: i16, y: i16) -> bool {
        self.mask & Self::bit(x, y) != 0
    }
    // Pairs of local cell corners in half-tile units. Adjacent cells share an interior edge.
    pub fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        (0..25i16)
            .filter(move |i| self.mask & (1 << i) != 0)
            .flat_map(move |i| {
                let (x, y) = (i % 5 - 2, i / 5 - 2);
                [(1, 0), (0, 1), (-1, 0), (0, -1)]
                    .into_iter()
                    .filter_map(move |(dx, dy)| {
                        if self.contains(x + dx, y + dy) {
                            return None;
                        }
                        let (u, v) = (2 * x + dx, 2 * y + dy);
                        Some((
                            ((u - dy) as i32, (v + dx) as i32),
                            ((u + dy) as i32, (v - dx) as i32),
                        ))
                    })
            })
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Navigation {
    pub enabled: bool,
    pub sites: [Option<Area>; 3],
    pub closing: Option<u32>,
    pub tour: Tour,
    pub bridgehead: Option<[i32; 3]>,
    pub opening: Option<Opening>,
    pub details: bool,
    pub capture_release: bool,
}
/// Driven by the client clock after the map's first, uncovering frame.
#[derive(Debug, Clone, Copy)]
pub struct Opening {
    path: [[i32; 3]; 3],
    ready: bool,
    last: Option<u32>,
    elapsed: u32,
}

impl Opening {
    const HOLD: u32 = 2000;
    const GATE: u32 = Self::HOLD + 700;
    const BACK: u32 = Self::GATE + Self::HOLD;
    const END: u32 = Self::BACK + 600;

    pub fn started(&self) -> bool {
        self.last.is_some()
    }

    pub fn map_ready(&mut self) {
        self.ready = true;
    }

    pub fn running(&self) -> bool {
        self.ready && !self.finished()
    }

    pub fn finished(&self) -> bool {
        self.elapsed >= Self::END
    }

    pub fn skip(&mut self) {
        self.elapsed = Self::END;
    }

    pub fn suspend(&mut self) {
        self.last = None;
    }

    pub fn focus(&self) -> Option<usize> {
        if !self.running() {
            return None;
        }
        match self.elapsed {
            0..Self::HOLD => Some(0),
            Self::GATE..Self::BACK => Some(1),
            _ => None,
        }
    }

    /// A steady one-second pulse at each stop, synchronized across the HUD.
    pub fn pulse(&self) -> i32 {
        let start = if self.elapsed < Self::GATE {
            0
        } else {
            Self::GATE
        };
        500 - ((self.elapsed - start) as i32 % 1000 - 500).abs()
    }

    pub fn step(&mut self, now: u32) -> [i32; 3] {
        if let Some(last) = self.last.replace(now) {
            self.elapsed = self
                .elapsed
                .saturating_add(now.wrapping_sub(last))
                .min(Self::END);
        }
        if let Some(site) = self.focus() {
            return self.path[site];
        }
        let (from, start, end) = if self.elapsed < Self::GATE {
            (0, Self::HOLD, Self::GATE)
        } else {
            (1, Self::BACK, Self::END)
        };
        let t = (self.elapsed - start) as f32 / (end - start) as f32;
        let eased = t * t * (3. - 2. * t);
        std::array::from_fn(|i| {
            let a = self.path[from][i];
            a + ((self.path[from + 1][i] - a) as f32 * eased).round() as i32
        })
    }
}

impl Navigation {
    pub fn begin_opening(&mut self) {
        if let (Some(bridge), Some(gate), Some(home)) =
            (self.sites[0], self.sites[1], self.bridgehead)
        {
            self.opening = Some(Opening {
                path: [bridge.coord, gate.coord, home],
                ready: false,
                last: None,
                elapsed: 0,
            });
        }
    }

    pub fn opening_active(&self) -> bool {
        self.opening.as_ref().is_some_and(Opening::running)
    }

    pub fn focus(&self) -> Option<usize> {
        self.opening.as_ref().and_then(Opening::focus)
    }

    pub fn owns_home_jump(&self, tick: u64, coord: [i32; 3]) -> bool {
        tick <= 1 && self.opening.is_some() && self.bridgehead == Some(coord)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Ready,
    Details,
    Close,
    Locate(usize),
}
pub fn inside([x, y, w, h]: BoxPx, (px, py): Point) -> bool {
    (x..x + w).contains(&px) && (y..y + h).contains(&py)
}
pub fn overlap([x, y, w, h]: BoxPx, [a, b, c, d]: BoxPx) -> bool {
    x < a + c && y < b + d && a < x + w && b < y + h
}
pub fn target_row([x, y, w, _]: BoxPx, id: usize) -> BoxPx {
    [
        x + 2,
        y + [131, 172, 272][id] * w / 390,
        w - 4,
        39 * w / 390,
    ]
}
pub fn details_button([x, y, w, _]: BoxPx, north: bool) -> BoxPx {
    let inset = 16 * w / 390;
    [
        x + inset,
        y + if north { 322 } else { 266 } * w / 390,
        w - 2 * inset,
        43 * w / 390,
    ]
}
pub fn tracker_buttons(rect: BoxPx, north: bool, preparing: bool) -> (BoxPx, Option<BoxPx>) {
    let [x, y, w, h] = details_button(rect, north);
    if !preparing {
        return ([x, y, w, h], None);
    }
    let gap = (w / 36).max(2);
    let left = (w - gap) / 2;
    let ready = [x + left + gap, y, w - left - gap, h];
    ([x, y, left, h], Some(ready))
}

pub fn tracker_hit(rect: BoxPx, north: bool, preparing: bool, point: Point) -> Option<Action> {
    let (details, ready) = tracker_buttons(rect, north, preparing);
    if ready.is_some_and(|r| inside(r, point)) {
        return Some(Action::Ready);
    }
    if inside(details, point) {
        return Some(Action::Details);
    }
    (0..if north { 3 } else { 2 })
        .find(|&i| inside(target_row(rect, i), point))
        .map(Action::Locate)
}

pub struct Book {
    pub bounds: BoxPx,
}
impl Book {
    pub fn new(w: i32, h: i32) -> Self {
        let (bw, bh) = ((w - 24).clamp(1, 880), (h - 24).clamp(1, 600));
        Self {
            bounds: [(w - bw) / 2, (h - bh) / 2, bw, bh],
        }
    }
    pub fn at(&self, x: i32, y: i32, w: i32, h: i32) -> BoxPx {
        let [a, b, c, d] = self.bounds;
        [a + x * c / 880, b + y * d / 600, w * c / 880, h * d / 600]
    }
    pub fn locate(&self, id: usize) -> BoxPx {
        self.at(718, [148, 227, 383][id], 120, 54)
    }
    pub fn close(&self) -> BoxPx {
        self.at(295, 514, 290, 60)
    }
    pub fn hit(&self, point: Point, north: bool) -> Option<Action> {
        if inside(self.close(), point) {
            return Some(Action::Close);
        }
        (0..if north { 3 } else { 2 })
            .find(|&i| inside(self.locate(i), point))
            .map(Action::Locate)
    }
}

pub fn edge_box([x, y, w, h]: BoxPx, panel: BoxPx, [tx, ty]: [i32; 2], used: &[BoxPx]) -> BoxPx {
    // Project a ray from the centre onto an inset viewport, then slide along
    // the edge to separate adjacent destinations and clear the tracker.
    let (cx, cy) = (x + w / 2, y + h / 2);
    let (dx, dy) = ((tx - cx) as f32, (ty - cy) as f32);
    let (rx, ry) = ((w / 2 - 34).max(1) as f32, (h / 2 - 32).max(1) as f32);
    let k = (dx.abs() / rx).max(dy.abs() / ry).max(0.001);
    let (a, b) = (cx + (dx / k) as i32 - 24, cy + (dy / k) as i32 - 22);
    let mut best = ([x + 8, y + 8, 48, 44], i64::MAX);
    for n in 0..=(w.max(h) / 42 + 1) {
        for step in [n * 42, -n * 42] {
            for (u, v) in [(a + step, b), (a, b + step)] {
                let rect = [u, v, 48, 44];
                if u >= x + 4
                    && u + 48 <= x + w - 4
                    && v >= y + 4
                    && v + 44 <= y + h - 4
                    && !overlap(rect, panel)
                    && !used.iter().any(|r| overlap(rect, *r))
                {
                    let score = i64::from(step).abs()
                        + if u > x + 18 && u + 66 < x + w && v > y + 18 && v + 62 < y + h {
                            500
                        } else {
                            0
                        };
                    if score < best.1 {
                        best = (rect, score);
                    }
                }
            }
        }
        if best.1 <= i64::from(n) * 42 {
            break;
        }
    }
    best.0
}
#[cfg(all(test, tests_app_presentation))]
mod tests {
    use super::*;

    #[test]
    fn two_second_tour_returns_once_and_can_be_interrupted() {
        let mut tour = Tour::default();
        let home = (13.0, 9.0);
        tour.start(0);
        assert_eq!(tour.step(800, home), Some(Move::Focus(0)));
        tour.arrived((120., 44.));
        assert_eq!(tour.step(2799, (120., 44.)), None);
        assert_eq!(tour.step(2800, (120., 44.)), Some(Move::Focus(1)));
        tour.arrived((400., 90.));
        assert_eq!(tour.step(4800, (400., 90.)), Some(Move::Return(home)));
        assert_eq!(tour.step(6100, home), None);
        tour.start(2);
        assert_eq!(tour.step(8100, home), Some(Move::Focus(2)));
        tour.arrived((601., 5.));
        assert_eq!(tour.step(10100, (601., 5.)), Some(Move::Return(home)));
        tour.start(2);
        tour.step(12000, home);
        tour.arrived((603., 5.));
        assert_eq!(tour.step(12100, (600., 5.)), None);
        assert_eq!(tour.step(15500, (603., 5.)), None);
        tour.start(0);
        tour.cancel();
        assert_eq!(tour.step(18000, home), None);
    }

    #[test]
    fn traced_cells_only_include_the_open_part_of_the_railway_bank() {
        let railway = Area::read([187 * 256 + 128, 176 * 256 + 128, 0], 2, |x, y| {
            x >= 187 || (x == 186 && y == 174)
        });
        assert_eq!(railway.mask.count_ones(), 16);
        assert!(!railway.contains(-1, 0));
        assert!(railway.contains(-1, -2));
        assert_eq!(railway.edges().count(), 18);
        let gate = Area::read([50560, 52864, 0], 1, |_, _| true);
        assert_eq!(gate.edges().count(), 12);
        assert!(!gate.contains(2, 0));
    }

    #[test]
    fn ready_and_details_use_disjoint_targets_and_return_to_one_button() {
        for w in [212, 284, 390] {
            let bounds = [42, 11, w, 400];
            for north in [false, true] {
                let (left, Some(right)) = tracker_buttons(bounds, north, true) else {
                    panic!()
                };
                assert!(!overlap(left, right));
                assert!(inside(
                    bounds,
                    (right[0] + right[2] - 1, right[1] + right[3] - 1)
                ));
                assert_eq!(
                    tracker_hit(bounds, north, true, (left[0], left[1])),
                    Some(Action::Details)
                );
                assert_eq!(
                    tracker_hit(bounds, north, true, (right[0] - 1, right[1])),
                    None
                );
                for point in [
                    (right[0], right[1]),
                    (right[0] + right[2] - 1, right[1] + right[3] - 1),
                ] {
                    assert_eq!(tracker_hit(bounds, north, true, point), Some(Action::Ready));
                    assert_eq!(
                        tracker_hit(bounds, north, false, point),
                        Some(Action::Details)
                    );
                }
                assert_eq!(
                    tracker_hit(bounds, north, true, (right[0] + right[2], right[1])),
                    None
                );
            }
        }
    }

    #[test]
    fn tracker_clicks_match_rendered_rows_and_never_reach_hidden_objectives() {
        for w in [212, 284, 390] {
            let bounds = [31, 15, w, 400];
            for open in [false, true] {
                for id in 0..3 {
                    let row = target_row(bounds, id);
                    let hit = tracker_hit(bounds, open, false, (row[0] + 2, row[1] + 2));
                    if id < 2 || open {
                        assert_eq!(hit, Some(Action::Locate(id)));
                    } else {
                        assert_ne!(hit, Some(Action::Locate(id)));
                    }
                }
                let b = details_button(bounds, open);
                assert_eq!(
                    tracker_hit(bounds, open, false, (b[0], b[1])),
                    Some(Action::Details)
                );
                assert_eq!(tracker_hit(bounds, open, false, (b[0] + b[2], b[1])), None);
                assert_eq!(tracker_hit(bounds, open, false, (0, 0)), None);
            }
        }
    }

    #[test]
    fn task_book_scales_and_hit_tests_all_three_locations() {
        for (w, h) in [(640, 480), (800, 600), (1280, 720), (1536, 1152)] {
            let book = Book::new(w, h);
            let [x, y, bw, bh] = book.bounds;
            assert!(x > 0 && y > 0 && x + bw < w && y + bh < h);
            for id in 0..3 {
                let [a, b, _, _] = book.locate(id);
                assert_eq!(book.hit((a, b), true), Some(Action::Locate(id)));
                if id == 2 {
                    assert_eq!(book.hit((a, b), false), None);
                }
            }
            let [x, y, _, _] = book.close();
            assert_eq!(book.hit((x, y), false), Some(Action::Close));
            assert_eq!(book.hit((0, 0), true), None);
        }
    }

    #[test]
    fn offscreen_points_stay_in_view_and_avoid_the_tracker() {
        let viewport = [0, 0, 1112, 688];
        let panel = [708, 14, 390, 360];
        let mut used = Vec::new();
        for point in [[3300, 30], [3200, 15], [-60, 30], [200, 800], [200, -100]] {
            let b = edge_box(viewport, panel, point, &used);
            assert!(b[0] >= 0 && b[1] >= 0 && b[0] + b[2] <= 1112 && b[1] + b[3] <= 688);
            assert!(!overlap(b, panel));
            assert!(!used.iter().any(|r| overlap(*r, b)));
            used.push(b);
        }
    }
}
