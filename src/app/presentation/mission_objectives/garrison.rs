//! Local post editor. Simulation orders, not this form, own combat state.
use super::*;
use crate::app::match_runtime::sim_host::SimHost;
use crate::sim::{
    combat::garrison_orders::{Post, post},
    command::GarrisonOrder,
};

const W: i32 = 344;
const H: i32 = 266;
const COLLAPSE: BoxPx = [304, 5, 34, 30];
const HELP: BoxPx = [268, 5, 30, 30];
const LESS: BoxPx = [12, 72, 32, 31];
const MORE: BoxPx = [300, 72, 32, 31];
const SLIDER: BoxPx = [51, 70, 242, 36];
const SHORTER: BoxPx = [12, 116, 27, 34];
const LONGER: BoxPx = [96, 116, 27, 34];
const TIMED: BoxPx = [131, 116, 97, 34];
const FOREVER: BoxPx = [234, 116, 98, 34];
const REACTIONS: [BoxPx; 3] = [[12, 161, 98, 34], [116, 161, 92, 34], [214, 161, 118, 34]];
const RESUME: BoxPx = [180, 215, 73, 36];
const RESET: BoxPx = [259, 215, 73, 36];

#[derive(Clone, Copy, Debug, Default)]
pub struct Editor {
    id: u64,
    collapsed: bool,
    help: bool,
    seconds: u32,
    pub drag: Option<u8>,
}

#[derive(Clone, Copy)]
pub struct Layout {
    pub bounds: BoxPx,
}

impl Layout {
    fn box_at(self, [a, b, c, d]: BoxPx) -> BoxPx {
        let [x, y, w, _] = self.bounds;
        [x + a * w / W, y + b * w / W, c * w / W, d * w / W]
    }
    fn value(self, x: i32, maximum: u8) -> u8 {
        let [left, _, width, _] = self.box_at(SLIDER);
        let w = width.max(1);
        (1 + ((x - left).clamp(0, w) * i32::from(maximum.saturating_sub(1)) + w / 2) / w) as u8
    }
}

fn layout(view: BoxPx, (cx, cy): Point, north: bool, collapsed: bool) -> Layout {
    let [x, y, vw, vh] = view;
    let tracker = crate::app::presentation::mission_layout::tracker_bounds(view, north);
    let w = W
        .min((tracker[0] - x - 10).max(1))
        .min((vh - 10).max(1) * W / H)
        .max(1);
    let h = if collapsed { 40 } else { H } * w / W;
    let place = |px: i32, py: i32| {
        [
            px.clamp(x, (x + vw - w).max(x)),
            py.clamp(y, (y + vh - h).max(y)),
            w,
            h,
        ]
    };
    let candidates = [
        place(cx + 78, cy - h / 2),
        place(cx - w - 78, cy - h / 2),
        place(cx - w / 2, cy + 64),
        place(cx - w / 2, cy - h - 92),
        place(x + 4, cy - h / 2),
    ];
    let bounds = candidates
        .into_iter()
        .find(|&b| !nav::overlap(b, tracker) && !nav::overlap(b, [cx - 45, cy - 50, 90, 85]))
        .unwrap_or_else(|| place(x, cy - h / 2));
    Layout { bounds }
}

pub fn selected(
    host: &SimHost,
    editor: Editor,
    view: BoxPx,
    cam: [f32; 2],
    zoom: f32,
    north: bool,
) -> Option<(Post, Editor, Layout)> {
    let sim = &host.runtime()?.simulation;
    let mut ids = sim.entities().selected_ids();
    let id = ids.next()?;
    if ids.next().is_some() {
        return None;
    }
    let info = post(sim, host.rules()?, id)?;
    let point = field::pixel(cam, zoom, info.center);
    if !nav::inside(view, point) {
        return None;
    }
    let editor = editor.for_post(id);
    Some((info, editor, layout(view, point, north, editor.collapsed)))
}
impl Editor {
    fn for_post(self, id: u64) -> Self {
        if self.id == id {
            self
        } else {
            Self {
                id,
                seconds: 30,
                ..Default::default()
            }
        }
    }
    pub fn slide(&mut self, b: Layout, x: i32, max: u8) {
        if self.drag.is_some() {
            self.drag = Some(b.value(x, max));
        }
    }
    pub fn release(&mut self) -> Option<GarrisonOrder> {
        self.drag.take().map(GarrisonOrder::Range)
    }
    pub fn cancel(&mut self) -> bool {
        if self.drag.take().is_some() {
            true
        } else if self.help {
            self.help = false;
            true
        } else if !self.collapsed {
            self.collapsed = true;
            true
        } else {
            false
        }
    }
    pub fn press(&mut self, b: Layout, p: Point, n: u8, max: u8) -> Option<GarrisonOrder> {
        let hit = |r| nav::inside(b.box_at(r), p);
        if hit(COLLAPSE) {
            self.collapsed = !self.collapsed;
            self.help = false;
        } else if hit(HELP) {
            self.help = !self.help;
            self.collapsed = false;
        } else if self.collapsed || self.help {
            return None;
        } else if hit(LESS) {
            return Some(GarrisonOrder::Range(n.saturating_sub(1).max(1)));
        } else if hit(MORE) {
            return Some(GarrisonOrder::Range(n.saturating_add(1).min(max)));
        } else if hit(SLIDER) {
            self.drag = Some(b.value(p.0, max));
        } else if hit(SHORTER) {
            self.seconds = self.seconds.saturating_sub(1).max(1);
        } else if hit(LONGER) {
            self.seconds = (self.seconds + 1).min(900);
        } else if hit(TIMED) {
            return Some(GarrisonOrder::QuietSeconds(self.seconds));
        } else if hit(FOREVER) {
            return Some(GarrisonOrder::Permanent);
        } else if hit(RESUME) {
            return Some(GarrisonOrder::Resume);
        } else if hit(RESET) {
            self.seconds = 30;
            return Some(GarrisonOrder::Reset);
        } else if let Some(i) = REACTIONS.into_iter().position(hit) {
            return Some(GarrisonOrder::Reaction(i as u8));
        }
        None
    }
    pub fn wheel(&mut self, steps: i32) {
        if !self.collapsed && !self.help {
            self.seconds = (self.seconds as i32 + steps.clamp(-900, 900)).clamp(1, 900) as u32;
        }
    }
}

impl Panel<'_> {
    fn ring(
        &mut self,
        v: BoxPx,
        zoom: f32,
        [x, y, z]: [i32; 3],
        cells: u8,
        ink: Color,
        dashed: bool,
    ) {
        let r = f32::from(cells) * 256.;
        let samples = (f32::from(cells) * 54. * zoom).clamp(48., 1600.) as usize;
        for i in 0..samples {
            if dashed && i % 6 >= 3 {
                continue;
            }
            let (sin, cos) = (std::f32::consts::TAU * i as f32 / samples as f32).sin_cos();
            let (a, b) = field::pixel(
                self.cam,
                zoom,
                [x + (r * cos) as i32, y + (r * sin) as i32, z],
            );
            if nav::inside(v, (a - 2, b - 2)) && nav::inside(v, (a + 2, b + 2)) {
                self.rect([a - 2, b - 2, 5, 5], DARK, 0.6);
                self.rect([a - 1, b - 1, 3, 3], ink, 0.96);
            }
        }
    }

    pub(super) fn garrison(
        &mut self,
        v: BoxPx,
        game: PresentationMatch<'_>,
        p: MissionProgress,
        cursor: Point,
    ) {
        let zoom = game.input.zoom_level();
        let Some((info, e, b)) = selected(
            game.sim_runtime,
            p.nav.garrison,
            v,
            self.cam,
            zoom,
            p.support.is_some(),
        ) else {
            return;
        };
        let limit = e.drag.unwrap_or(info.limit).min(info.maximum);
        let quiet = info.orders.permanent || info.remaining > 0;
        if !e.collapsed {
            self.ring(v, zoom, info.center, limit, GREEN, quiet);
            if info.shortest > 0 && limit > info.shortest {
                self.ring(v, zoom, info.center, info.shortest, GOLD, quiet);
            }
        }
        let strings = self.strings;
        let t = |key: &str| strings.text(key);
        let rect = |r| b.box_at(r);
        self.rect(b.bounds, DARK, 0.97);
        self.rect(rect([0, 0, W, 2]), if quiet { GOLD } else { GREEN }, 1.);
        self.line(
            rect([13, 9, 142, 22]),
            &format!("{}  {}/{}", t("KW:G_GARRISON"), info.count, info.capacity),
            WHITE,
            0.,
        );
        let (label, tint) = if info.orders.spotted {
            ("KW:G_EXPOSED", RED)
        } else {
            ("KW:G_HIDDEN", GREEN)
        };
        self.line(rect([158, 10, 100, 20]), &t(label), tint, 0.5);
        let button = |panel: &mut Panel<'_>, r: BoxPx, label: &str, on: bool| {
            let [x, y, w, h] = r;
            panel.rect(
                rect(r),
                if on {
                    GREEN
                } else if nav::inside(rect(r), cursor) {
                    EDGE
                } else {
                    [39, 57, 63]
                },
                1.,
            );
            panel.line(
                rect([x + 3, y + (h - 20) / 2, w - 6, 20]),
                label,
                if on { DARK } else { WHITE },
                0.5,
            );
        };
        button(self, HELP, "i", e.help);
        button(self, COLLAPSE, if e.collapsed { "+" } else { "-" }, false);
        if e.collapsed {
            return;
        }
        self.rect(rect([12, 40, 320, 1]), EDGE, 1.);
        if e.help {
            for (i, key) in [
                "KW:G_FIRE_INFO",
                "KW:G_WARN",
                "KW:G_SPOT",
                "KW:G_RANGE_INFO",
                "KW:G_TIME_INFO",
            ]
            .into_iter()
            .enumerate()
            {
                self.line(
                    rect([14, 58 + i as i32 * 41, 316, 20]),
                    &t(key),
                    if i == 1 { GOLD } else { WHITE },
                    0.,
                );
            }
            return;
        }
        self.line(rect([13, 47, 135, 20]), &t("KW:G_FIRE_RANGE"), MUTED, 0.);
        self.line(
            rect([155, 46, 176, 22]),
            &format!("{limit} / {} {}", info.maximum, t("KW:G_CELLS")),
            GREEN,
            1.,
        );
        button(self, LESS, "-", false);
        button(self, MORE, "+", false);
        let x = SLIDER[0]
            + SLIDER[2] * i32::from(limit - 1) / i32::from(info.maximum.saturating_sub(1).max(1));
        self.rect(rect([SLIDER[0], 85, SLIDER[2], 5]), EDGE, 1.);
        self.rect(rect([SLIDER[0], 85, x - SLIDER[0], 5]), GREEN, 1.);
        self.rect(rect([x - 5, 77, 10, 21]), WHITE, 1.);
        button(self, SHORTER, "-", false);
        button(self, LONGER, "+", false);
        self.line(
            rect([40, 123, 55, 20]),
            &format!("{}{}", e.seconds, t("KW:G_SEC")),
            WHITE,
            0.5,
        );
        button(self, TIMED, &t("KW:G_QUIET"), info.remaining > 0);
        button(self, FOREVER, &t("KW:G_FOREVER"), info.orders.permanent);
        for (i, key) in ["KW:G_RETURN", "KW:G_NEVER", "KW:G_DETECTED"]
            .into_iter()
            .enumerate()
        {
            button(self, REACTIONS[i], &t(key), i == usize::from(info.reaction));
        }
        self.rect(rect([12, 205, 320, 1]), EDGE, 1.);
        let status = if info.orders.permanent {
            t("KW:G_FOREVER")
        } else if info.remaining > 0 {
            format!(
                "{}  {:02}:{:02}",
                t("KW:G_HOLD"),
                info.remaining / 60,
                info.remaining % 60
            )
        } else if limit < info.maximum {
            t("KW:G_LIMIT")
        } else {
            t("KW:G_READY")
        };
        self.line(
            rect([13, 222, 160, 22]),
            &status,
            if quiet { GOLD } else { GREEN },
            0.,
        );
        button(self, RESUME, &t("KW:G_RESUME"), false);
        button(self, RESET, &t("KW:G_DEFAULT"), false);
    }
}

#[cfg(all(test, tests_app_presentation))]
mod tests {
    use super::*;
    #[test]
    fn garrison_panel_stays_in_view_and_clear_of_objectives() {
        for v in [[0, 24, 528, 430], [8, 30, 1080, 600], [0, 40, 2310, 1200]] {
            for p in [
                (12, 40),
                (v[2] - 6, v[1] + 5),
                (v[2] - 12, v[3] - 10),
                (v[2] / 2, v[3] / 2),
            ] {
                let b = layout(v, p, true, false);
                let [x, y, w, h] = b.bounds;
                assert!(nav::inside(v, (x, y)) && nav::inside(v, (x + w - 1, y + h - 1)));
                assert!(!nav::overlap(
                    b.bounds,
                    crate::app::presentation::mission_layout::tracker_bounds(v, true)
                ));
                assert_eq!(b.value(x - 999, 12), 1);
                assert_eq!(b.value(x + w + 999, 12), 12);
                assert_eq!(b.value(x + 20, 1), 1);
            }
        }
    }
    #[test]
    fn garrison_drag_previews_and_submits_once() {
        let b = layout([0, 0, 1280, 720], (400, 300), false, false);
        let mut e = Editor::default().for_post(8);
        let [x, y, w, _] = b.box_at(SLIDER);
        assert!(e.press(b, (x + w / 2, y + 2), 8, 12).is_none());
        assert!(e.drag.is_some());
        e.slide(b, x + w + 1, 12);
        assert_eq!(e.drag, Some(12));
        assert!(matches!(e.release(), Some(GarrisonOrder::Range(12))));
        assert!(e.release().is_none());
        e.collapsed = true;
        assert!(!e.for_post(9).collapsed);
    }
}
