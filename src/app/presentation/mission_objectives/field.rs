//! Project terrain names and the actual tagged cell edges, without changing visibility.
mod signals;
use super::*;
use crate::app::presentation::{sidebar_render, sidebar_surface};
use crate::util::lepton::absolute_leptons_to_screen;

const COLOURS: [Color; 3] = [[123, 255, 203], [142, 219, 255], [255, 213, 106]];
const NUMBERS: [&str; 3] = ["1", "2", "3"];
const TITLES: [&str; 3] = ["KW:SITE1", "KW:SITE2", "KW:SITE3"];

// Pre-metadata maps used a fixed set of anchors. An explicit "-" disables a layer.
const LEGACY_WATERWAYS: &str = "KW:RIVER,179,203,0,-2/178,214,0,-2/179,199,0,-2/180,231,0,-2/177,171,0,-2/186,256,0,-2|\
    KW:CREEK,152,203,0,-2/151,215,0,-2/150,221,0,-2/148,185,0,-2";
const LEGACY_PLACES: &str = "KW:PLACE24,24,0,0,0,1,0|KW:PLACE26,26,0,0,0,0,1|KW:PLACE39,39,0,0,0,0,0|\
    KW:PLACE40,40,0,0,0,1,0|KW:PLACE41,41,0,0,0,1,0|KW:PLACE42,42,0,0,104,0,0|KW:PLACE43,43,0,0,0,0,0|\
    KW:PLACE54,54,0,0,0,0,0|KW:PLACE21,21,0,0,0,0,0|KW:PLACE22,22,0,0,0,0,0|KW:SAND,0,149,169,0,1,0";

fn integers<const N: usize>(row: &str) -> Option<[i32; N]> {
    let mut result = [0; N];
    let mut fields = row.split(',');
    for v in &mut result {
        *v = fields.next()?.parse().ok()?;
    }
    fields.next().is_none().then_some(result)
}

fn place(row: &str) -> Option<(&str, [i32; 6])> {
    let (key, data) = row.split_once(',')?;
    let values = integers(data)?;
    match values {
        [0, 1..=399, 1..=399, 0..=4096, 0..=1, 0..=1]
        | [1..=999, 0, 0, 0..=4096, 0..=1, 0..=1] => Some((key, values)),
        _ => None,
    }
}

fn span(row: &str) -> Option<[i32; 4]> {
    let values = integers(row)?;
    match values {
        [_, _, 0, 0] => None,
        [1..=399, 1..=399, -16..=16, -16..=16] => Some(values),
        _ => None,
    }
}

fn fits(view: BoxPx, b: BoxPx) -> bool {
    nav::inside(view, (b[0], b[1])) && nav::inside(view, (b[0] + b[2] - 1, b[1] + b[3] - 1))
}
fn site_clearance(id: usize, zoom: f32) -> i32 {
    // The tower spans the road. Leave the west gate's high ridge
    // visible at every scale, including during the opening sweep.
    let height = match id {
        1 => 112.,
        2 => 75.,
        _ => 45.,
    };
    (height * zoom).round() as i32
}

fn active(p: MissionProgress, id: usize) -> bool {
    id < 2 || p.support == Some(Support::Active) || p.nav.focus() == Some(id)
}
pub(super) fn pixel(cam: [f32; 2], zoom: f32, [x, y, z]: [i32; 3]) -> Point {
    let (u, v) = absolute_leptons_to_screen(x, y, z);
    (
        ((u - cam[0]) * zoom).round() as i32,
        ((v - cam[1]) * zoom).round() as i32,
    )
}

fn tower_bounds((x, y): Point, zoom: f32) -> BoxPx {
    let half = (75. * zoom).ceil() as i32;
    let up = (102. * zoom).ceil() as i32;
    [x - half, y - up, 2 * half, up + (36. * zoom).ceil() as i32]
}

// Prefer the exact point. Move a name by a few line heights before hiding it.
fn place_rect(view: BoxPx, used: &[BoxPx], (x, y): Point, w: i32, h: i32) -> Option<BoxPx> {
    if w > view[2] || h > view[3] || !nav::inside(view, (x, y)) {
        return None;
    }
    let left = (x - w / 2).clamp(view[0], view[0] + view[2] - w);
    for (u, v) in [
        (0, 0),
        (0, -1),
        (0, 1),
        (-1, 0),
        (1, 0),
        (0, -2),
        (0, 2),
        (0, -3),
        (0, 3),
        (-1, 2),
        (1, 2),
    ] {
        let r = [left + u * (w / 2 + 8), y - h / 2 + v * (h + 6), w, h];
        if fits(view, r) && !used.iter().any(|b| nav::overlap(*b, r)) {
            return Some(r);
        }
    }
    None
}

fn warning(schedule: &str, elapsed: u32) -> Option<(i32, i32)> {
    schedule.split('|').find_map(|row| {
        let mut c = row.split(',');
        let start = c.next()?.parse::<u32>().ok()?;
        let end = c.next()?.parse::<u32>().ok()?;
        let from = c.next()?.parse::<i32>().ok()?;
        let to = c.next()?.parse::<i32>().ok()?;
        ((start..end).contains(&elapsed)
            && c.next().is_none()
            && from != to
            && (0..=701).contains(&from)
            && (0..=701).contains(&to))
        .then_some((from, to))
    })
}

struct ApproachArrow {
    tip: Point,
    tail: Point,
    wings: [Point; 2],
    bounds: BoxPx,
}

fn approach_arrow(
    view: BoxPx,
    used: &[BoxPx],
    a: Point,
    b: Point,
    zoom: f32,
) -> Option<ApproachArrow> {
    let dx = (a.0 - b.0) as f32;
    let dy = (a.1 - b.1) as f32;
    let len = dx.hypot(dy);
    if len < 1. {
        return None;
    }
    let at = |d: f32, s: f32| {
        (
            b.0 + ((d * dx - s * dy) / len).round() as i32,
            b.1 + ((d * dy + s * dx) / len).round() as i32,
        )
    };
    // Step away from a contested label, but never past the routing point.
    for advance in [0., 32., 64., 96., 128., 160.] {
        let offset = 104. * zoom + advance;
        if offset >= len {
            break;
        }
        let tip = at(offset, 0.);
        let tail = at((offset + 84.).min(len), 0.);
        if (tip.0 - tail.0).abs().max((tip.1 - tail.1).abs()) < 28 {
            continue;
        }
        let bounds = [
            tip.0.min(tail.0) - 15,
            tip.1.min(tail.1) - 15,
            (tip.0 - tail.0).abs() + 30,
            (tip.1 - tail.1).abs() + 30,
        ];
        if fits(view, bounds) && !used.iter().any(|r| nav::overlap(*r, bounds)) {
            return Some(ApproachArrow {
                bounds,
                tip,
                tail,
                wings: [at(offset + 18., -11.), at(offset + 18., 11.)],
            });
        }
    }
    None
}

impl Panel<'_> {
    fn incoming(&self, p: MissionProgress) -> Option<(i32, i32)> {
        if p.triggered.is_some() || (p.paused() && p.nav.visit.is_none()) {
            return None;
        }
        warning(
            self.strings.table()?.get("KW:AXES")?,
            p.duration.saturating_sub(p.remaining),
        )
    }

    fn terrain_word(&mut self, [x, y, w, h]: BoxPx, label: &str, ink: Color) {
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 2)] {
            self.line([x + dx, y + dy, w, h], label, DARK, 0.5);
        }
        self.line([x, y, w, h], label, ink, 0.5);
    }

    // Thick strokes made out of the same white texture as the mission panel.
    fn stroke(&mut self, bounds: BoxPx, (x, y): Point, (u, v): Point, c: Color, r: i32) {
        let n = ((x - u).abs().max((y - v).abs()) + 1) / 2;
        for i in 0..=n {
            let a = x + (u - x) * i / n.max(1);
            let b = y + (v - y) * i / n.max(1);
            let rect = [a - r, b - r, r * 2 + 1, r * 2 + 1];
            if fits(bounds, rect) {
                self.rect(rect, c, 1.);
            }
        }
    }

    fn edge_arrow(&mut self, view: BoxPx, rect: BoxPx, target: Point, id: Option<usize>) {
        let c = id.map_or([255, 109, 65], |i| COLOURS[i]);
        let [l, t, w, h] = rect;
        let (x, y) = (l + w / 2, t + h / 2);
        let dx = (target.0 - x) as f32;
        let dy = (target.1 - y) as f32;
        let len = dx.hypot(dy).max(1.);
        let local = |a: f32, b: f32| {
            (
                x + ((dx * a - dy * b) / len).round() as i32,
                y + ((dy * a + dx * b) / len).round() as i32,
            )
        };
        self.rect([x - 12, y - 12, 24, 24], DARK, 0.96);
        self.line([x - 11, y - 11, 22, 22], id.map_or("!", |i| NUMBERS[i]), c, 0.5);
        for (colour, r) in [(DARK, 3), (c, 2)] {
            for side in [-1., 1.] {
                self.stroke(view, local(21., 0.), local(14., 9. * side), colour, r);
            }
        }
    }

    pub(super) fn field(
        &mut self,
        view: BoxPx,
        game: PresentationMatch<'_>,
        p: MissionProgress,
        dispatches: Option<BoxPx>,
        plate: Option<BoxPx>,
    ) {
        let zoom = game.input.zoom_level();
        let cam = self.cam;
        let panel =
            crate::app::presentation::mission_layout::tracker_bounds(view, p.support.is_some());
        let mut used = vec![panel];
        used.extend(dispatches);
        // Text and solid quads render in separate passes. Reserve the entire
        // illustrated panel before placing names or off-screen indicators.
        used.extend(plate);
        for (id, area) in p.nav.sites.into_iter().enumerate() {
            let Some(area) = area.filter(|_| active(p, id)) else {
                continue;
            };
            let focused = p.nav.focus() == Some(id);
            let c = if focused { GOLD } else { COLOURS[id] };
            let (x, y) = pixel(cam, zoom, area.coord);
            let reach = (160. * zoom).ceil() as i32;
            if nav::overlap(view, [x - reach, y - reach, 2 * reach, 2 * reach]) {
                self.zone(view, area, zoom, c, focused);
            }
            if !nav::inside(view, (x, y)) || nav::inside(panel, (x, y)) {
                let rect = nav::edge_box(view, panel, [x, y], &used);
                self.edge_arrow(view, rect, (x, y), Some(id));
                used.push(rect);
                continue;
            }
            let name = self.strings.text(TITLES[id]);
            let w = 46 + name.chars().count() as i32 * 24;
            let top = y - site_clearance(id, zoom) - 49;
            let tx = (x - w / 2).clamp(view[0] + 2, (view[0] + view[2] - w - 2).max(view[0] + 2));
            let offsets = [top, y + 38, top - 44, y + 82];
            if let Some(rect) = offsets
                .iter()
                .map(|&t| [tx, t, w, 36])
                .find(|b| fits(view, *b) && !used.iter().any(|r| nav::overlap(*r, *b)))
            {
                let [a, b, _, _] = rect;
                let stem = if b < y { b + 36 } else { b };
                let end = if b >= y {
                    y + 10
                } else if id == 1 {
                    y - (84. * zoom).round() as i32
                } else {
                    y - 10
                };
                self.stroke(view, (x, stem), (x, end), DARK, 1);
                self.stroke(view, (x, stem), (x, end), c, 0);
                if focused {
                    self.rect([a - 2, b - 2, w + 4, 40], GOLD, 1.);
                    let tip = (a + w / 2, b - 8);
                    for dx in [-10, 10] {
                        self.stroke(view, tip, (tip.0 + dx, tip.1 - 10), GOLD, 2);
                    }
                }
                self.rect(rect, DARK, 0.98);
                self.rect([a + 3, b + 3, 30, 30], c, 1.);
                self.line([a + 3, b + 5, 30, 26], NUMBERS[id], DARK, 0.5);
                self.line([a + 39, b + 5, w - 44, 26], &name, c, 0.5);
                used.push(rect);
            }
        }
        if let Some(target) = signals::target(p) {
            self.pin(view, panel, &mut used, target, zoom);
        }
        // Cartographic type has a subtle shadow and no floating plaque. Don't
        // paint place names on top of a numbered objective or the sidebar.
        let Some(rt) = game.sim_runtime.runtime() else {
            return;
        };
        let sim = &rt.simulation;
        // Keep the terrain names outside the actual loss zones, including their leaders.
        for (id, site) in p.nav.sites.into_iter().enumerate() {
            if let Some(area) = site.filter(|_| active(p, id)) {
                let (x, y) = pixel(cam, zoom, area.coord);
                let r = (((if id == 2 { 150.0 } else { 90.0 }) * zoom).ceil() as i32) + 7;
                used.push([x - r, y - r / 2, r * 2, r + 9]);
            }
        }
        let screen = |x: i32, y: i32| pixel(cam, zoom, [x * 256 + 128, y * 256 + 128, 0]);
        let project = |id| {
            sim.session()
                .waypoint_cell(id)
                .map(|(x, y)| screen(x.into(), y.into()))
        };
        if let Some((from, to)) = self.incoming(p)
            && let (Some(a), Some(b)) = (project(from), project(to))
            && let Some(arrow) = approach_arrow(view, &used, a, b, zoom)
        {
            for (c, r) in [(DARK, 4), ([255, 139, 94], 2)] {
                self.stroke(view, arrow.tail, arrow.tip, c, r);
                for wing in arrow.wings {
                    self.stroke(view, arrow.tip, wing, c, r);
                }
            }
            used.push(arrow.bounds);
        }
        // An entire word travels together. Try spans on either side of a crossing, never
        // scatter isolated characters on the bank or write through a plaque.
        let font = (23. * zoom.clamp(0.8, 1.3)).round() as i32;
        let labels = self.strings.table();
        let rivers = labels.and_then(|t| t.get("KW:WATERWAYS")).unwrap_or(LEGACY_WATERWAYS);
        for (key, spans) in rivers.split('|').filter_map(|item| item.split_once(',')) {
            let label = self.strings.text(key);
            let count = label.chars().count() as i32;
            if !(1..=8).contains(&count) {
                continue;
            }
            for [x, y, dx, dy] in spans.split('/').filter_map(span) {
                let first = screen(x, y);
                let last = screen(x + (count - 1) * dx, y + (count - 1) * dy);
                let w = font + 6;
                let box_px = [
                    first.0.min(last.0) - w / 2,
                    first.1.min(last.1) - w / 2,
                    (last.0 - first.0).abs() + w,
                    (last.1 - first.1).abs() + w,
                ];
                if !fits(view, box_px) || used.iter().any(|b| nav::overlap(*b, box_px)) {
                    continue;
                }
                for (i, ch) in label.chars().enumerate() {
                    let (u, v) = screen(x + i as i32 * dx, y + i as i32 * dy);
                    self.terrain_word(
                        [u - w / 2, v - font / 2, w, font],
                        &ch.to_string(),
                        [184, 232, 243],
                    );
                }
                used.push(box_px);
                break;
            }
        }
        let mut name_at = |coord: [i32; 3], key: &str, major: bool, tower: bool| {
            let point = pixel(cam, zoom, coord);
            if !nav::inside(view, point) || (!major && zoom < 0.57) {
                return;
            }
            if tower {
                used.push(tower_bounds(point, zoom));
            }
            let label = self.strings.text(key);
            let size = ((if major { 27. } else { 22. }) * zoom.clamp(0.8, 1.3)).round() as i32;
            let width = label.chars().count() as i32 * size + 8;
            if let Some(rect) = place_rect(view, &used, point, width, size + 4) {
                self.terrain_word(
                    rect,
                    &label,
                    if major {
                        [255, 235, 182]
                    } else {
                        [248, 238, 207]
                    },
                );
                used.push(rect);
            }
        };
        let places = labels.and_then(|t| t.get("KW:PLACES")).unwrap_or(LEGACY_PLACES);
        for (key, [wp, x, y, z, major, tower]) in places.split('|').filter_map(place) {
            let (x, y) = if wp == 0 {
                (x, y)
            } else {
                if wp == p.nav.plan.sites[2] && active(p, 2) {
                    continue;
                }
                let Some((x, y)) = sim.session().waypoint_cell(wp) else { continue };
                (i32::from(x), i32::from(y))
            };
            name_at([x * 256 + 128, y * 256 + 128, z], key, major == 1, tower == 1);
        }
    }

    pub(super) fn radar(
        &mut self,
        platform: &PlatformState,
        renderer: &RendererState,
        screen: &GameScreen,
        game: PresentationMatch<'_>,
        settings: &RetailOptionsProfile,
        p: MissionProgress,
    ) {
        let presentation = game.match_presentation;
        if !sidebar_render::minimap_shown(presentation) {
            return;
        }
        let Some(mm) = presentation.radar().minimap() else {
            return;
        };
        let rect = sidebar_render::active_minimap_screen_rect(
            platform,
            renderer,
            screen,
            game.sim_runtime,
            presentation,
            game.sim_runtime.rules(),
            settings,
        );
        let frame = sidebar_surface::sidebar_frame(
            platform,
            settings,
            renderer,
            screen,
            presentation.sidebar_layout_spec(),
        );
        let [x, y, w, h] = frame.rect_to_frame_px(rect);
        let aperture = [x, y, w, h];
        // Report a direction even when the camera is on the other front.
        if let Some((from, to)) = self.incoming(p)
            && let Some(rt) = game.sim_runtime.runtime()
        {
            let dot = |id| {
                let (u, v) = rt.simulation.session().waypoint_cell(id)?;
                let dots = mm.build_marker_dots_in_rect(
                    0.,
                    0.,
                    x as f32,
                    y as f32,
                    w as f32,
                    h as f32,
                    [((u as u16, v as u16), rgb(RED))],
                );
                let pos = dots.first()?.position;
                Some((pos[0].round() as i32 + 1, pos[1].round() as i32 + 1))
            };
            if let (Some(a), Some(b)) = (dot(from), dot(to)) {
                let (u, v) = ((a.0 - b.0) as f32, (a.1 - b.1) as f32);
                let distance = u.hypot(v);
                if distance >= 1. {
                    let at = |d: f32, s: f32| {
                        (
                            b.0 + ((u * d - v * s) / distance).round() as i32,
                            b.1 + ((v * d + u * s) / distance).round() as i32,
                        )
                    };
                    for (c, r) in [(DARK, 2), ([255, 139, 94], 1)] {
                        for end in [at(19., 0.), at(10., 4.), at(10., -4.)] {
                            self.stroke(aperture, at(6., 0.), end, c, r);
                        }
                    }
                }
            }
        }
        for (id, site) in p.nav.sites.into_iter().enumerate() {
            let Some(area) = site.filter(|_| active(p, id)) else {
                continue;
            };
            let (u, v) = area.cell();
            let dots = mm.build_marker_dots_in_rect(
                0.,
                0.,
                x as f32,
                y as f32,
                w as f32,
                h as f32,
                [((u as u16, v as u16), rgb(COLOURS[id]))],
            );
            let Some(dot) = dots.first() else { continue };
            let (a, b) = (
                dot.position[0].round() as i32 + 1,
                dot.position[1].round() as i32 + 1,
            );
            let focused = p.nav.focus() == Some(id);
            let c = if focused { GOLD } else { COLOURS[id] };
            if focused {
                let r = 8 + p.nav.opening.as_ref().map_or(0, nav::Opening::pulse) / 60;
                for sign in [-1, 1] {
                    self.stroke(
                        aperture,
                        (a - r, b + sign * r),
                        (a + r, b + sign * r),
                        GOLD,
                        1,
                    );
                    self.stroke(
                        aperture,
                        (a + sign * r, b - r),
                        (a + sign * r, b + r),
                        GOLD,
                        1,
                    );
                }
            }
            let (dx, dy) = [(-15, 10), (12, 14), (11, -16)][id];
            let rect = [a + dx - 8, b + dy - 9, 16, 18];
            if fits(aperture, rect) {
                self.stroke(aperture, (a, b), (a + dx, b + dy), c, 1);
                self.rect(rect, DARK, 1.);
                self.line(rect, NUMBERS[id], c, 0.5);
            }
            if fits(aperture, [a - 2, b - 2, 5, 5]) {
                self.rect([a - 2, b - 2, 5, 5], c, 1.);
            }
        }
        if let Some([u, v, _]) = signals::target(p) {
            let cell = ((u / 256) as u16, (v / 256) as u16);
            let dots = mm.build_marker_dots_in_rect(
                0., 0., x as f32, y as f32, w as f32, h as f32, [(cell, rgb(RED))],
            );
            if let Some(dot) = dots.first() {
                self.radar_pin(aperture, (
                    dot.position[0].round() as i32 + 1,
                    dot.position[1].round() as i32 + 1,
                ));
            }
        }
    }
}

#[cfg(all(test, tests_app_presentation))]
mod map_label_tests {
    use super::*;

    #[test]
    fn translucent_spans_do_not_double_paint_or_fill_gaps_between_cells() {
        let site = Area::read([128, 128, 0], 2, |x, y| {
            matches!((x, y), (0, 0) | (1, 0) | (0, 1) | (2, -2))
        });
        let view = [0, 0, 640, 360];
        for zoom in [1., 4. / 3., 2.] {
            let cam = [-155., -80.];
            let mut spans = Vec::new();
            signals::area_spans(view, site, cam, zoom, |b| spans.push(b));
            assert!(spans.iter().all(|&b| fits(view, b)));
            for pair in spans.windows(2) {
                let [a, b] = [pair[0], pair[1]];
                assert!(a[1] < b[1] || (a[1] == b[1] && a[0] + a[2] < b[0]));
            }
            for (x, y, inside) in [(0, 0, true), (1, 0, true), (0, 1, true),
                (1, 1, false), (1, -1, false), (2, -2, true)] {
                let at = pixel(cam, zoom, [128 + x * 256, 128 + y * 256, 0]);
                assert_eq!(spans.iter().any(|&b| nav::inside(b, at)), inside);
            }
        }
    }

    #[test]
    fn terrain_text_and_marker_strokes_clear_the_illustration_and_the_soldier() {
        let view = [0, 0, 1752, 1080];
        let card = nav::Plate::new(nav::Intel::Rifle, 1920, 1080);
        assert!(place_rect(view, &[card.panel], (130, 520), 100, 26).is_none());
        if let Some(rect) = place_rect(view, &[card.panel], (664, 598), 96, 31) {
            assert!(!nav::overlap(rect, card.panel));
        }
        assert!(!signals::ring_segment(18, true));
        assert!(signals::ring_segment(18, false));
        assert!(signals::ring_segment(6, true));
    }

    #[test]
    fn west_gate_title_clears_the_tower_at_every_zoom() {
        for zoom in [0.5_f32, 0.75, 1.0, 1.5, 2.0] {
            assert!(site_clearance(1, zoom) >= (105. * zoom).ceil() as i32);
            assert_eq!(site_clearance(0, zoom), (45. * zoom).round() as i32);
            assert_eq!(site_clearance(2, zoom), (75. * zoom).round() as i32);
        }
    }

    #[test]
    fn map_labels_validate_bounds_and_flags() {
        assert_eq!(place("KW:TOWN,13,0,0,25,1,0"), Some(("KW:TOWN", [13, 0, 0, 25, 1, 0])));
        assert_eq!(place("KW:FIELD,0,122,241,0,0,0").unwrap().1[2], 241);
        assert!(place("KW:TOWN,1,0,0,0,3,0").is_none());
        assert!(place("KW:TOWN,0,-2,222,0,0,0").is_none());
        assert!(place("KW:TOWN,0,122,241,0,0").is_none());
        assert_eq!(span("100,80,-2,1"), Some([100, 80, -2, 1]));
        assert!(span("100,80,0,0").is_none());
        assert!(span("100,80,0,2147483647").is_none());
    }

    #[test]
    fn east_gate_name_leaves_the_closed_doors_visible() {
        let view = [0, 0, 1100, 750];
        for zoom in [0.7, 1., 1.5, 2.] {
            let point = (553, 430);
            let tower = tower_bounds(point, zoom);
            let label = place_rect(view, &[tower], point, 116, 31).unwrap();
            assert!(!nav::overlap(tower, label));
        }
    }

    #[test]
    fn keep_type_inside_map_and_clear_of_the_objective_and_dispatch() {
        let view = [0, 0, 800, 500];
        let blocks = [[400, 200, 150, 88], [0, 0, 320, 84]];
        for anchor in [(455, 236), (775, 300), (26, 94)] {
            let name = place_rect(view, &blocks, anchor, 108, 24).unwrap();
            assert!(fits(view, name));
            assert!(!blocks.iter().any(|b| nav::overlap(*b, name)));
        }
        assert!(place_rect(view, &[view], (455, 236), 108, 24).is_none());
        assert!(place_rect(view, &[], (450, 0), 801, 24).is_none());
    }

    #[test]
    fn arrow_steps_clear_of_the_bridge_diamond_and_hud() {
        let view = [0, 0, 1140, 900];
        let target = (520, 434);
        let reserved = [[423, 386, 194, 97], [805, 0, 335, 270]];
        let arrow = approach_arrow(view, &reserved, (1060, 210), target, 1.).unwrap();
        assert!(arrow.tip.0 < arrow.tail.0 && arrow.tip.1 > arrow.tail.1);
        assert!(!reserved.iter().any(|b| nav::overlap(*b, arrow.bounds)));
        assert!(approach_arrow(view, &[view], (1060, 210), target, 1.).is_none());
        assert!(approach_arrow(view, &[], target, target, 1.).is_none());
    }

    #[test]
    fn warnings_have_a_half_open_window_and_ignore_bad_rows() {
        let schedule = "oops|132,150,65,60|190,200,63,64|2,6,-1,1|8,12,1,1";
        for second in [0, 3, 9, 131, 150, 189, 200, 900] {
            assert_eq!(warning(schedule, second), None);
        }
        assert_eq!(warning(schedule, 132), Some((65, 60)));
        assert_eq!(warning(schedule, 149), Some((65, 60)));
        assert_eq!(warning(schedule, 190), Some((63, 64)));
    }
}
