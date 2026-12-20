//! Report pins and the exact tagged footprint, in tactical viewport pixels.
use super::*;

const ALERT: Color = [255, 109, 65];
const HOT: Color = [255, 244, 180];

// The two ellipses are HUD geometry above the unit sprites. Omit the
// rear arc under the soldier's torso. The small radar ring remains closed.
pub(super) fn ring_segment(step: i32, ground: bool) -> bool {
    !ground || !(16..=21).contains(&step)
}

fn phase() -> f32 {
    (crate::app::match_runtime::frame_pacer::wall_clock_ms() % 1650) as f32 / 1650.
}

pub(super) fn target(p: MissionProgress) -> Option<[i32; 3]> {
    let signal = p.nav.signal?;
    if p.nav.visit.is_some_and(|v| v.waypoint != signal.waypoint) {
        return None;
    }
    signal.coord
}

fn corner(area: Area, cam: [f32; 2], zoom: f32, (u, v): Point) -> Point {
    let [x, y, z] = area.coord;
    pixel(cam, zoom, [x + u * 128, y + v * 128, z])
}

// Even-odd scan conversion of the exposed edges. Sampling each row at
// y + 0.5 avoids shared vertices and preserves holes, even on fractional zoom.
pub(super) fn area_spans(
    [left, top, width, height]: BoxPx,
    area: Area,
    cam: [f32; 2],
    zoom: f32,
    mut emit: impl FnMut(BoxPx),
) {
    let mut crossings = Vec::new();
    for (a, b) in area.edges() {
        let (x, y) = corner(area, cam, zoom, a);
        let (u, v) = corner(area, cam, zoom, b);
        for row in y.min(v).max(top)..y.max(v).min(top + height) {
            let t = ((row - y) as f32 + 0.5) / (v - y) as f32;
            let col = x + (t * (u - x) as f32).round() as i32;
            crossings.push((row, col.clamp(left, left + width)));
        }
    }
    crossings.sort_unstable();
    for pair in crossings.chunks_exact(2) {
        let (row, start) = pair[0];
        let (end_row, end) = pair[1];
        if row == end_row && end > start {
            emit([start, row, end - start, 1]);
        }
    }
}

impl Panel<'_> {
    pub(super) fn zone(&mut self, view: BoxPx, area: Area, zoom: f32, color: Color, focus: bool) {
        let cam = self.cam;
        let alpha = if focus { 0.34 } else { 0.20 };
        area_spans(view, area, cam, zoom, |span| self.rect(span, color, alpha));
        let at = |p| corner(area, cam, zoom, p);
        let r = zoom.round().max(1.) as i32 + i32::from(focus);
        for (ink, radius) in [(DARK, r + 1), (color, r)] {
            for (a, b) in area.edges() {
                self.stroke(view, at(a), at(b), ink, radius);
            }
        }
        // Consecutive directed edges alternate parity, including at corners.
        // A moving glint crosses the shared vertex without jumping to a new path.
        let head = 2. * phase();
        for (a, b) in area.edges() {
            let offset = (a.0 + a.1).div_euclid(2).rem_euclid(2) as f32;
            let (x, y) = at(a);
            let (u, v) = at(b);
            let point = |t: f32| {
                (
                    x + ((u - x) as f32 * t).round() as i32,
                    y + ((v - y) as f32 * t).round() as i32,
                )
            };
            for h in [head - offset, head - offset + 2.] {
                let start = (h - 0.48).max(0.);
                let end = h.min(1.);
                if end > start {
                    self.stroke(view, point(start), point(end), [255; 3], r);
                }
            }
        }
    }

    fn ellipse(&mut self, view: BoxPx, (x, y): Point, rx: i32, ry: i32, ink: Color, r: i32) {
        let mut last = (x + rx, y);
        for step in 1..=24 {
            let (sin, cos) = (std::f32::consts::TAU * step as f32 / 24.).sin_cos();
            let next = (
                x + (rx as f32 * cos).round() as i32,
                y + (ry as f32 * sin).round() as i32,
            );
            if ring_segment(step, rx > ry) {
                self.stroke(view, last, next, ink, r);
            }
            last = next;
        }
    }

    pub(super) fn pin(
        &mut self,
        view: BoxPx,
        panel: BoxPx,
        used: &mut Vec<BoxPx>,
        target: [i32; 3],
        zoom: f32,
    ) {
        let foot @ (x, y) = pixel(self.cam, zoom, target);
        let scale = zoom.max(0.85);
        let px = |n: f32| (n * scale).round() as i32;
        let bob = 0.5 - 0.5 * (phase() * std::f32::consts::TAU).cos();
        let tip = y - px(36. + bob * 5.);
        let bounds = [x - px(29.), tip - px(25.), px(58.), y - tip + px(42.)];
        if !fits(view, bounds) || used.iter().any(|&b| nav::overlap(b, bounds)) {
            let rect = nav::edge_box(view, panel, [x, y], used);
            self.edge_arrow(view, rect, foot, None);
            used.push(rect);
            return;
        }
        let outer = px(24. + bob * 4.);
        let r = px(1.).max(1);
        for (inner, rim, radius) in [(DARK, DARK, r + 1), (HOT, ALERT, r)] {
            self.ellipse(view, foot, outer, outer / 2, rim, radius);
            self.ellipse(view, foot, px(17.), px(8.), inner, radius);
        }
        for (ink, radius) in [(DARK, r + px(3.)), (ALERT, r + px(2.)), (HOT, r)] {
            for dx in [-px(11.), px(11.)] {
                self.stroke(view, (x, tip), (x + dx, tip - px(11.)), ink, radius);
            }
        }
        used.push(bounds);
    }

    pub(super) fn radar_pin(&mut self, view: BoxPx, center: Point) {
        let outer = 10 + (3. * phase()).round() as i32;
        for (ink, r) in [(DARK, 2), (ALERT, 1)] {
            self.ellipse(view, center, outer, outer, ink, r);
        }
        let (x, y) = center;
        if fits(view, [x - 4, y - 4, 9, 9]) {
            self.rect([x - 4, y - 4, 9, 9], DARK, 1.);
            self.rect([x - 3, y - 3, 7, 7], HOT, 1.);
        }
    }
}
