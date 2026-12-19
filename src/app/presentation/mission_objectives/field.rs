//! Project terrain names and the actual tagged cell edges, without changing visibility.
use super::*;
use crate::app::presentation::{sidebar_render, sidebar_surface};
use crate::util::lepton::absolute_leptons_to_screen;

const COLOURS: [Color; 3] = [[123, 255, 203], [142, 219, 255], [255, 213, 106]];
const NUMBERS: [&str; 3] = ["1", "2", "3"];
const TITLES: [&str; 3] = ["KW:SITE1", "KW:SITE2", "KW:SITE3"];

fn fits(view: BoxPx, b: BoxPx) -> bool {
    nav::inside(view, (b[0], b[1])) && nav::inside(view, (b[0] + b[2] - 1, b[1] + b[3] - 1))
}
fn active(p: MissionProgress, id: usize) -> bool {
    id < 2 || p.support == Some(Support::Active)
}
fn pixel(cam: [f32; 2], zoom: f32, [x, y, z]: [i32; 3]) -> Point {
    let (u, v) = absolute_leptons_to_screen(x, y, z);
    (
        ((u - cam[0]) * zoom).round() as i32,
        ((v - cam[1]) * zoom).round() as i32,
    )
}

impl Panel<'_> {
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

    fn border(&mut self, view: BoxPx, area: Area, zoom: f32, c: Color, half_cell: i32) {
        let cam = self.cam;
        let [x, y, z] = area.coord;
        let corner = |(u, v): Point| pixel(cam, zoom, [x + u * half_cell, y + v * half_cell, z]);
        for (colour, r) in [(DARK, 2), (c, 1)] {
            for (a, b) in area.edges() {
                self.stroke(view, corner(a), corner(b), colour, r);
            }
        }
    }

    fn edge_arrow(&mut self, view: BoxPx, rect: BoxPx, target: Point, id: usize) {
        let c = COLOURS[id];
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
        self.line([x - 11, y - 11, 22, 22], NUMBERS[id], c, 0.5);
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
    ) {
        let zoom = game.input.zoom_level();
        let cam = self.cam;
        let panel =
            crate::app::presentation::mission_layout::tracker_bounds(view, p.support.is_some());
        let mut used = vec![panel];
        used.extend(dispatches);
        for (id, area) in p.nav.sites.into_iter().enumerate() {
            let Some(area) = area.filter(|_| active(p, id)) else {
                continue;
            };
            let focused = p.nav.focus() == Some(id);
            let c = if focused { GOLD } else { COLOURS[id] };
            let (x, y) = pixel(cam, zoom, area.coord);
            let reach = (160. * zoom).ceil() as i32;
            if nav::overlap(view, [x - reach, y - reach, 2 * reach, 2 * reach]) {
                self.border(view, area, zoom, c, 128);
            }
            if focused {
                let pulse = p.nav.opening.as_ref().map_or(0, nav::Opening::pulse);
                // A second, expanding perimeter follows the actual CellTags.
                self.border(view, area, zoom, GOLD, 142 + pulse / 25);
            }
            if !nav::inside(view, (x, y)) || nav::inside(panel, (x, y)) {
                let rect = nav::edge_box(view, panel, [x, y], &used);
                self.edge_arrow(view, rect, (x, y), id);
                used.push(rect);
                continue;
            }
            let name = self.strings.text(TITLES[id]);
            let w = 46 + name.chars().count() as i32 * 24;
            let top = y - ((if id == 2 { 75. } else { 45. }) * zoom).round() as i32 - 49;
            let tx = (x - w / 2).clamp(view[0] + 2, (view[0] + view[2] - w - 2).max(view[0] + 2));
            let offsets = [top, y + 38, top - 44, y + 82];
            if let Some(rect) = offsets
                .iter()
                .map(|&t| [tx, t, w, 36])
                .find(|b| fits(view, *b) && !used.iter().any(|r| nav::overlap(*r, *b)))
            {
                let [a, b, _, _] = rect;
                let stem = if b < y { b + 36 } else { b };
                let end = if b < y { y - 10 } else { y + 10 };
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
        // Cartographic type has a subtle shadow and no floating plaque. Don't
        // paint place names on top of a numbered objective or the sidebar.
        let Some(rt) = game.sim_runtime.runtime() else {
            return;
        };
        let sim = &rt.simulation;
        let mut name_at = |coord: [i32; 3], key: &str, major: bool, water: bool| {
            let (x, y) = pixel(cam, zoom, coord);
            if !nav::inside(view, (x, y)) || (!major && zoom < 0.57) {
                return;
            }
            let label = self.strings.text(key);
            let size = ((if major { 26. } else { 21. }) * zoom.clamp(0.8, 1.3)).round() as i32;
            let width = label.chars().count() as i32 * size + 8;
            let rect = [x - width / 2, y - size / 2, width, size];
            if !fits(view, rect) || used.iter().any(|r| nav::overlap(*r, rect)) {
                return;
            }
            let [a, b, w, h] = rect;
            self.line([a + 1, b + 2, w, h], &label, DARK, 0.5);
            self.line(
                rect,
                &label,
                if water {
                    [178, 223, 225]
                } else {
                    [233, 220, 174]
                },
                0.5,
            );
            used.push(rect);
        };
        for (wp, key) in [
            (24, "KW:PLACE24"),
            (26, "KW:PLACE26"),
            (39, "KW:PLACE39"),
            (40, "KW:PLACE40"),
            (41, "KW:PLACE41"),
            (42, "KW:PLACE42"),
            (43, "KW:PLACE43"),
            (54, "KW:PLACE54"),
            (21, "KW:PLACE21"),
            (22, "KW:PLACE22"),
        ] {
            if wp == 54 && active(p, 2) {
                continue;
            }
            if let Some((x, y)) = sim.session().waypoint_cell(wp) {
                name_at(
                    [
                        i32::from(x) * 256 + 128,
                        i32::from(y) * 256 + 128,
                        if wp == 42 { 104 } else { 0 },
                    ],
                    key,
                    wp == 24 || wp == 40 || wp == 41,
                    false,
                );
            }
        }
        // Original authored water/sand polygons, away from both crossings.
        for (x, y, key, water) in [
            (177, 230, "KW:RIVER", true),
            (151, 219, "KW:CREEK", true),
            (149, 169, "KW:SAND", false),
        ] {
            name_at([x * 256 + 128, y * 256 + 128, 0], key, true, water);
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
    }
}
