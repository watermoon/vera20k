//! Navigation is local presentation state. No commands are sent to units.
pub type BoxPx = [i32; 4];
pub type Point = (i32, i32);

/// Scenario metadata is read once alongside the mission timer. The defaults
/// keep older mods (which shipped without any of these fields) playable.
#[derive(Clone, Copy, Debug)]
pub struct DefencePlan {
    pub home: i32,
    pub sites: [i32; 3],
    pub warnings: [i32; 4],
    intros: [u8; 2],
    legacy: bool,
}

impl Default for DefencePlan {
    fn default() -> Self {
        Self {
            home: 22,
            sites: [64, 23, 54],
            warnings: [65, 63, 23, 64],
            intros: [1, 5],
            legacy: true,
        }
    }
}

fn waypoint(s: &str) -> Option<i32> {
    if s.is_empty() || s.len() > 3 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

impl DefencePlan {
    pub fn parse(sites: &str, warnings: &str, intros: &str) -> Option<Self> {
        fn points<const N: usize>(list: &str) -> Option<[i32; N]> {
            list.split(',').map(waypoint).collect::<Option<Vec<_>>>()?.try_into().ok()
        }
        let [home, a, b, c] = points(sites)?;
        let [rifle, gun] = points(intros)?;
        if rifle > 99 || gun > 99 || (rifle != 0 && rifle == gun) {
            return None;
        }
        Some(Self {
            home,
            sites: [a, b, c],
            warnings: points(warnings)?,
            intros: [rifle as u8, gun as u8],
            legacy: false,
        })
    }

    pub fn intel(self, wave: u8) -> Option<Intel> {
        if wave == 0 {
            return None;
        }
        self.intros.iter().position(|&w| w == wave).map(|i| [Intel::Rifle, Intel::Gun][i])
    }
}

/// One presentation-only round trip. No simulation tick is needed to advance it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Outbound,
    Hold,
    Return,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intel {
    Guard,
    Rifle,
    Gun,
}

impl Intel {
    pub fn picture_key(self) -> &'static str {
        match self {
            Self::Guard => "KW:ART_GUARD",
            Self::Rifle => "KW:ART_RIFLE",
            Self::Gun => "KW:ART_GUN",
        }
    }

    pub fn image(self) -> &'static str {
        match self {
            Self::Guard => "kwguard.png",
            Self::Rifle => "kwrifle.png",
            Self::Gun => "kwgun.png",
        }
    }
}

/// Shared geometry for both rendering and hit testing at native resolution.
pub struct Plate {
    pub panel: BoxPx,
    guard: bool,
    scale: f32,
}

impl Plate {
    pub fn new(kind: Intel, w: i32, h: i32) -> Self {
        let guard = kind == Intel::Guard;
        let scale = (w as f32 / 1920.).min(h as f32 / 1080.);
        let px = |v: f32| (v * scale).round() as i32;
        let (width, height) = if guard { (px(1480.), px(790.)) } else { (px(610.), px(670.)) };
        let x = if guard { (w - width) / 2 } else { px(34.) };
        let y = if guard { (h - height) / 2 } else { h - height - px(76.) };
        Self { panel: [x, y, width, height], scale, guard }
    }

    pub fn at(&self, x: i32, y: i32, w: i32, h: i32) -> BoxPx {
        let px = |v: i32| (v as f32 * self.scale).round() as i32;
        [self.panel[0] + px(x), self.panel[1] + px(y), px(w), px(h)]
    }

    pub fn button(&self) -> BoxPx {
        if self.guard { self.at(772, 684, 652, 66) } else { self.at(30, 583, 550, 60) }
    }

    pub fn image(&self) -> BoxPx {
        if self.guard { self.at(42, 156, 666, 444) } else { self.at(30, 100, 550, 367) }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Visit {
    pub introduction: Option<Intel>,
    pub next_intro: Option<Intel>,
    pub waypoint: i32,
    pub home: (f32, f32),
    pub phase: Phase,
    // One timed event and one cell-entry support change can share a frame.
    pub next: Option<i32>,
    last: Option<u64>,
    elapsed: u64,
}

impl Visit {
    const TRAVEL: u64 = 650;
    const HOLD: u64 = 2000;

    pub fn new(waypoint: i32, home: (f32, f32)) -> Self {
        Self {
            waypoint,
            home,
            phase: Phase::Outbound,
            introduction: None,
            next_intro: None,
            next: None,
            last: None,
            elapsed: 0,
        }
    }

    pub fn suspend(&mut self) {
        self.last = None;
    }

    pub fn intel(&self) -> Option<Intel> {
        if self.phase == Phase::Hold { self.introduction } else { None }
    }

    pub fn ready(&self) -> bool {
        self.intel().is_some() && self.elapsed >= Self::HOLD
    }

    pub fn confirm(&mut self) -> bool {
        if !self.ready() {
            return false;
        }
        self.phase = Phase::Return;
        self.elapsed = 0;
        self.last = None;
        true
    }

    pub fn continuation(self) -> Option<Self> {
        if self.phase == Phase::Done {
            self.next.map(|waypoint| Self {
                introduction: self.next_intro,
                ..Self::new(waypoint, self.home)
            })
        } else {
            Some(self)
        }
    }

    pub fn step(&mut self, now: u64, target: (f32, f32)) -> (f32, f32) {
        if let Some(last) = self.last.replace(now) {
            self.elapsed = self.elapsed.saturating_add(now.saturating_sub(last));
        }
        let (from, to, duration, next) = match self.phase {
            Phase::Outbound => (self.home, target, Self::TRAVEL, Phase::Hold),
            Phase::Hold => (target, target, Self::HOLD, Phase::Return),
            Phase::Return => (target, self.home, Self::TRAVEL, Phase::Done),
            Phase::Done => return self.home,
        };
        if self.ready() {
            return target;
        }
        if self.elapsed >= duration {
            // Start the next interval on this draw, never before arrival.
            self.phase = next;
            self.elapsed = 0;
            return to;
        }
        let t = self.elapsed as f32 / duration as f32;
        let k = t * t * (3. - 2. * t);
        (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k)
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

/// A report supplies the announced location. A wave can additionally follow
/// one of its visible members, without revealing positions under the shroud.
#[derive(Clone, Copy, Debug)]
pub struct Signal {
    pub waypoint: i32,
    pub wave: Option<u8>,
    pub coord: Option<[i32; 3]>,
    tracked: bool,
    frames: u8,
}

pub(super) fn wave_entry(label: &str) -> Option<(u8, i32)> {
    let (number, entry) = label.split_once('_')?;
    if number.len() != 2 || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let wave = number.parse::<u8>().ok().filter(|&n| n > 0)?;
    let waypoint = waypoint(entry)?;
    Some((wave, waypoint))
}

impl Signal {
    pub fn from_plan(key: &str, plan: DefencePlan) -> Option<(Self, bool)> {
        let (waypoint, wave, visit) = match key {
            "KW:EAST" => (plan.warnings[0], None, false),
            "KW:BANK" => (plan.warnings[1], None, false),
            "KW:WEST" => (plan.warnings[2], None, false),
            "KW:LAST" => (plan.warnings[3], None, false),
            _ => {
                // The map, not the entrance or a timer, marks a batch leader.
                let (label, visit) = if let Some(s) = key.strip_prefix("KW:MAJOR") {
                    (s, true)
                } else {
                    (key.strip_prefix("KW:WAVE")?, false)
                };
                let (wave, waypoint) = wave_entry(label)?;
                if plan.legacy && !matches!(waypoint, 61 | 62 | 65) {
                    return None;
                }
                (waypoint, Some(wave), visit)
            }
        };
        Some((Self { waypoint, wave, coord: None, tracked: false, frames: 75 }, visit))
    }

    /// Only committed simulation frames consume the five-second signal.
    pub fn update(&mut self, actor: Option<[i32; 3]>, site: Option<[i32; 3]>) -> bool {
        if self.frames == 0 {
            return false;
        }
        self.frames -= 1;
        if !self.tracked && actor.is_some() {
            log::info!("Mission signal wave={:?} actor={actor:?}", self.wave);
        }
        self.tracked |= actor.is_some();
        self.coord = if self.tracked { actor } else { site };
        true
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Navigation {
    pub plan: DefencePlan,
    pub priority_unit: Option<crate::sim::intern::InternedId>,
    pub signal: Option<Signal>,
    pub introductions: bool,
    pub enabled: bool,
    pub sites: [Option<Area>; 3],
    pub closing: Option<u32>,
    pub visit: Option<Visit>,
    pub bridgehead: Option<[i32; 3]>,
    pub opening: Option<Opening>,
    pub details: bool,
    pub capture_release: bool,
    pub garrison: super::mission_objectives::garrison::Editor,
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
        if self.visit.is_some_and(|v| v.waypoint == self.plan.sites[2]) {
            return Some(2);
        }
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
    fn mission_layout_uses_authored_waypoints_and_intro_waves() {
        let plan = DefencePlan::parse("17,21,31,41", "10,11,12,13", "2,7").unwrap();
        assert_eq!(plan.home, 17);
        assert_eq!(plan.sites, [21, 31, 41]);
        assert_eq!(plan.intel(7), Some(Intel::Gun));
        assert_eq!(plan.intel(2), Some(Intel::Rifle));
        assert_eq!(plan.intel(5), None);
        assert_eq!(Signal::from_plan("KW:WEST", plan).unwrap().0.waypoint, 12);
        assert_eq!(Signal::from_plan("KW:MAJOR07_80", plan).unwrap().0.waypoint, 80);
        assert!(Signal::from_plan("KW:MAJOR07_1000", plan).is_none());
        assert!(DefencePlan::parse("17,21,31", "1,2,3,4", "2,7").is_none());
        assert!(DefencePlan::parse("17,21,31,41", "1,-2,3,4", "2,7").is_none());
        assert!(DefencePlan::parse("17,21,31,41", "1,2,3,4", "2,2").is_none());
        assert_eq!(DefencePlan::parse("17,21,31,41", "1,2,3,4", "0,0").unwrap().intel(5), None);
    }

    #[test]
    fn visit_holds_two_full_seconds_after_arrival_then_restores_the_exact_view() {
        let home = (13.25, -4.5);
        let target = (305.75, 399.5);
        let mut visit = Visit::new(65, home);
        assert_eq!(visit.step(100, target), home);
        assert_eq!(visit.step(425, target), (159.5, 197.5));
        // A late draw must not count any travel time as time spent on site.
        assert_eq!(visit.step(1100, target), target);
        assert_eq!(visit.phase, Phase::Hold);
        assert_eq!(visit.step(3099, target), target);
        assert_eq!(visit.phase, Phase::Hold);
        assert_eq!(visit.step(3100, target), target);
        assert_eq!(visit.phase, Phase::Return);
        assert_eq!(visit.step(3425, target), (159.5, 197.5));
        assert_eq!(visit.step(3750, target), home);
        assert_eq!(visit.phase, Phase::Done);
    }

    #[test]
    fn visit_does_not_spend_its_hold_in_the_background_or_skip_a_nearby_site() {
        let at = (0.5, 10.);
        let mut visit = Visit::new(54, at);
        visit.step(0, at);
        visit.step(650, at);
        visit.step(900, at);
        visit.suspend();
        visit.step(90000, at);
        visit.step(91749, at);
        assert_eq!(visit.phase, Phase::Hold);
        visit.step(91750, at);
        assert_eq!(visit.phase, Phase::Return);
        assert_eq!(visit.step(92400, at), at);
        assert_eq!(visit.phase, Phase::Done);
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
