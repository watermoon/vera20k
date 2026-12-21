//! Opt-in briefing and live objectives for timed defence scenarios.

use super::mission_navigation::{self as nav, Area, Book, BoxPx, Point};
mod dispatches;
mod field;
mod journal;
mod intel;
pub mod garrison;

use super::mission_progress::{Briefing, Condition, MissionProgress, Support, support};
use super::world::PresentationMatch;
use crate::app::persistence::options_profile::RetailOptionsProfile;
use crate::app::{PlatformState, renderer_state::RendererState, strings::Strings};
use crate::render::{batch::SpriteInstance, bit_font::BitFont};
use crate::sim::world::Simulation;
use crate::ui::game_screen::GameScreen;

// Wave 01 is authored as TeamType 04000000. Read the live team on the
// committed frame, never from a presentation snapshot with a dormant roster.
fn wave_target(sim: &Simulation, wave: u8, priority: Option<crate::sim::intern::InternedId>) -> Option<[i32; 3]> {
    let viewer = sim.session().active_player_view_house()?;
    let expected = 0x0400_0000 + u32::from(wave.checked_sub(1)?);
    let team = sim.team_script_vm().teams_in_order().find(|t| {
        t.team_type_id()
            .and_then(|id| u32::from_str_radix(sim.interner().resolve(id), 16).ok())
            == Some(expected)
    })?;
    // Mark the support weapon when a wave brings one. Retain the first
    // visible rifleman as a fallback if the gunner has been lost.
    team.members().filter_map(|id| {
        if !sim.entities().is_live_on_map(id) {
            return None;
        }
        let entity = sim.entities().get(id)?;
        let pos = &entity.position;
        let cell = (pos.rx(), pos.ry());
        if sim.clicked_cell_is_shrouded(viewer, cell) != Ok(false) {
            return None;
        }
        let [x, y] = crate::sim::movement::ground_pose::position_world_xy(pos);
        let z = pos.exact_z_leptons().or_else(|| {
            sim.trigger_cell_coord((cell.0 as i16, cell.1 as i16)).map(|c| c[2])
        })?;
        let gunner = Some(entity.type_ref()) == priority;
        Some((gunner, [x, y, z]))
    }).min_by_key(|(gunner, _)| !gunner).map(|(_, coord)| coord)
}

impl MissionProgress {
    pub fn install(sim: &Simulation, strings: &Strings) -> Option<Self> {
        let session = sim.session();
        if session.game_mode_nonzero()
            || session.is_observer_view()
            || !session
                .map_name()
                .eq_ignore_ascii_case(strings.table()?.get("KW:OBJECTIVES")?)
            || !sim.trigger_runtime().deployment_owner(sim.interner().resolve(session.current_house()?))
        {
            return None;
        }
        let timer = sim
            .trigger_runtime()
            .trigger_definition_view("01000001")?
            .actions
            .into_iter()
            .find(|a| a.kind == 27)?
            .value?;
        if timer <= 0 {
            return None;
        }
        let mut p = Self::new(timer as u32, 0);
        let labels = strings.table()?;
        if let Some(sites) = labels.get("KW:DEFENCE") {
            p.nav.plan = nav::DefencePlan::parse(
                sites,
                labels.get("KW:WARNINGS")?,
                labels.get("KW:INTRO_WAVES")?,
            )?;
        }
        p.nav.priority_unit = sim.interner().get(labels.get("KW:PRIORITY_UNIT").unwrap_or("IJMG"));
        p.waiting = false; // Only a fresh map load arms the start button.
        p.refresh(sim);
        p.nav.enabled = strings.table()?.get("KW:DETAILS").is_some();
        p.nav.introductions = strings.table()?.get("KW:INTEL_OK").is_some();
        if p.nav.enabled && strings.table()?.get("KW:READY").is_some() {
            p.deployment = sim
                .trigger_runtime()
                .deployment_times()
                .filter(|&(_, attack)| attack < p.duration);
        }
        if p.nav.enabled {
            p.nav.bridgehead = session
                .waypoint_cell(p.nav.plan.home)
                .and_then(|cell| sim.trigger_cell_coord(cell));
            // Capture actual CellTags before a one-shot trigger consumes them.
            p.nav.sites = p.nav.plan.sites.map(|wp| {
                let center = session.waypoint_cell(wp)?;
                let terrain = sim.resolved_terrain()?;
                let tag = |cell| {
                    sim.trigger_runtime()
                        .cell_tag(terrain.native_cell_identity(cell))
                };
                let slot = tag(center)?;
                Some(Area::read(
                    sim.trigger_cell_coord(center)?,
                    2,
                    |x, y| tag((x, y)) == Some(slot),
                ))
            });
            p.nav.closing = sim
                .trigger_runtime()
                .trigger_definition_view("01000007")
                .and_then(|d| d.events.into_iter().find(|e| e.kind == 13))
                .and_then(|e| u32::try_from(e.value).ok());
        }
        Some(p)
    }

    /// Called on the simulation thread's completed frame, never on the
    /// detached presentation copy. Only scalar facts survive into a draw.
    pub fn refresh(&mut self, sim: &Simulation) {
        if self.triggered.is_some() {
            return;
        }
        let Some(house) = sim
            .session()
            .current_house()
            .and_then(|id| sim.houses().get(&id))
        else {
            return;
        };
        if let Some(signal) = self.nav.signal.as_mut() {
            let actor = signal.wave.and_then(|wave| wave_target(sim, wave, self.nav.priority_unit));
            let site = sim.session().waypoint_cell(signal.waypoint)
                .and_then(|cell| sim.trigger_cell_coord(cell));
            if !signal.update(actor, site) {
                self.nav.signal = None;
            }
        }
        let runtime = sim.trigger_runtime();
        let status = support(
            runtime.local_variable_is_set(0),
            runtime.local_variable_is_set(1),
            runtime.local_variable_is_set(2),
        );
        if status != self.support {
            log::info!("Mission objectives support={status:?}");
        }
        self.support = status;
        self.observe(
            sim.session().scenario_timer_view().map(|(left, _)| left),
            house.tracking().infantry().max(0) as u32,
            runtime.mission_report().map(|(key, _)| key),
        );
        if let Some(reason) = self.triggered {
            log::info!(
                "Mission objectives {reason:?} remaining={} defenders={} support={:?}",
                self.remaining,
                self.defenders,
                self.support
            );
        }
    }
}

type Color = [u8; 3];
const GOLD: Color = [255, 224, 158];
const GREEN: Color = [120, 237, 181];
const RED: Color = [255, 150, 127];
const WHITE: Color = [245, 246, 235];
const DARK: Color = [16, 25, 30];
const EDGE: Color = [85, 107, 110];
const MUTED: Color = [196, 214, 216];

fn body_height(tracker_width: i32) -> i32 {
    (25 * tracker_width / 390).max(1)
}

fn rgb(c: Color) -> [f32; 3] {
    c.map(|v| f32::from(v) / 255.0)
}

struct Panel<'a> {
    font: &'a BitFont,
    strings: &'a Strings,
    cam: [f32; 2],
    fill: &'a mut Vec<SpriteInstance>,
    text: &'a mut Vec<SpriteInstance>,
}

impl Panel<'_> {
    fn rect(&mut self, [x, y, w, h]: [i32; 4], color: Color, alpha: f32) {
        if w <= 0 || h <= 0 {
            return;
        }
        self.fill.push(SpriteInstance {
            position: [self.cam[0] + x as f32, self.cam[1] + y as f32],
            size: [w as f32, h as f32],
            uv_size: [1.0; 2],
            tint: rgb(color),
            alpha,
            ..Default::default()
        });
    }

    // Each line owns its width. Fit inside it even with a different font or window size.
    fn line(&mut self, [x, y, w, h]: [i32; 4], label: &str, color: Color, align: f32) {
        let tw = self.font.text_width(label).max(1) as f32;
        let scale = (h as f32 / self.font.cell_height()).min(w as f32 / tw);
        let start = x as f32 + (w as f32 - tw * scale) * align;
        self.text.extend(self.font.build_text(
            label,
            start.round(),
            y as f32,
            scale,
            0.0,
            rgb(color),
            self.cam,
        ));
    }

    fn briefing(&mut self, w: i32, h: i32, duration: &str, cursor: (f32, f32)) {
        let layout = Briefing::new(w, h);
        let [x, y, bw, bh] = layout.panel;
        let s = self.strings;
        self.rect([0, 0, w, h], DARK, 0.52);
        self.rect(layout.panel, GOLD, 1.0);
        self.rect([x + 2, y + 2, bw - 4, bh - 4], DARK, 1.0);
        self.line(
            [x + 12, y + bh / 14, bw - 24, bh / 11],
            &s.text("KW:TITLE"),
            GOLD,
            0.5,
        );
        self.rect([x + 40, y + bh / 5, bw - 80, 2], EDGE, 1.0);
        let goal = s.text("KW:WIN_RULE").replace("{duration}", duration);
        for (pct, label, color) in [(25, "KW:VICTORY", GREEN), (38, "KW:DEFEAT", RED)] {
            self.line(
                [x + 36, y + bh * pct / 100, bw / 6, bh / 15],
                &s.text(label),
                color,
                0.0,
            );
        }
        let left = x + bw / 4;
        for (pct, label, color) in [
            (25, goal, GREEN),
            (38, s.text("KW:ANY"), RED),
            (48, s.text("KW:BRIDGE_RULE"), WHITE),
            (57, s.text("KW:GATE_RULE"), WHITE),
            (66, s.text("KW:FALLEN_RULE"), WHITE),
        ] {
            self.line(
                [left, y + bh * pct / 100, bw * 3 / 4 - 24, bh / 16],
                &label,
                color,
                0.0,
            );
        }
        let [bx, by, bw, bh] = layout.button;
        self.rect(
            layout.button,
            if layout.hit(cursor.0 as i32, cursor.1 as i32) {
                WHITE
            } else {
                GOLD
            },
            1.0,
        );
        self.line(
            [bx, by + bh / 4, bw, bh / 2],
            &s.text("KW:BEGIN"),
            DARK,
            0.5,
        );
    }

    fn tracker(&mut self, viewport: [i32; 4], p: MissionProgress, duration: &str, cursor: Point) {
        let s = self.strings;
        let [x, y, w, h] = super::mission_layout::tracker_bounds(viewport, p.support.is_some());
        let unit = |v: i32| (v * w / 390).max(1);
        let inset = unit(20);
        let left = x + inset;
        let inner = w - 2 * inset;
        let bounds = [x, y, w, h];
        self.rect([x, y, w, h], EDGE, 1.0);
        self.rect([x + 2, y + 2, w - 4, h - 4], DARK, 0.97);
        let goal = format!(
            "{}  {}",
            s.text("KW:VICTORY"),
            s.text("KW:HOLD").replace("{duration}", duration)
        );
        let body = body_height(w);
        self.line([left, y + unit(27), unit(198), body], &goal, GREEN, 0.0);
        let clock = if p.triggered == Some(Condition::Held) {
            format!("+ {}", s.text("KW:TRIGGERED"))
        } else {
            format!("{:02}:{:02}", p.remaining / 60, p.remaining % 60)
        };
        self.line(
            [left + unit(202), y + unit(16), unit(148), unit(42)],
            &clock,
            GREEN,
            1.0,
        );
        self.rect([left, y + unit(73), inner, unit(8)], EDGE, 1.0);
        self.rect([left, y + unit(73), p.filled(inner), unit(8)], GREEN, 1.0);
        let failure = format!("{}  {}", s.text("KW:DEFEAT"), s.text("KW:ANY"));
        self.line([left, y + unit(99), inner, unit(24)], &failure, RED, 0.0);
        let safe = s.text("KW:SAFE");
        let alive = s.text("KW:ALIVE").replace("{n}", &p.defenders.to_string());
        for (at, condition, key, status) in [
            (139, Condition::Bridge, "KW:BROKEN", &safe),
            (180, Condition::Gate, "KW:GATE_LOST", &safe),
            (221, Condition::Fallen, "KW:NO_TROOPS", &alive),
        ] {
            let hit = p.triggered == Some(condition);
            let top = y + unit(at);
            let site = match condition {
                Condition::Bridge => Some(0),
                Condition::Gate => Some(1),
                _ => None,
            };
            let label = if p.nav.enabled
                && let Some(id) = site
            {
                let row = nav::target_row(bounds, id);
                if p.nav.focus() == Some(id) {
                    self.rect(row, [83, 65, 32], 1.);
                    self.rect([row[0], row[1], unit(6), row[3]], GOLD, 1.);
                } else if nav::inside(row, cursor) && !hit {
                    self.rect(row, [40, 65, 71], 1.);
                }
                format!("{}   {}", id + 1, s.text(key))
            } else {
                s.text(key)
            };
            if hit {
                self.rect([x + 2, top - unit(6), w - 4, unit(38)], [75, 35, 33], 1.0);
            }
            self.line(
                [left, top, unit(180), body],
                &label,
                if hit {
                    RED
                } else if site.is_some() && p.nav.focus() == site {
                    GOLD
                } else {
                    WHITE
                },
                0.0,
            );
            let state = if hit {
                format!("! {}", s.text("KW:TRIGGERED"))
            } else {
                status.clone()
            };
            self.line(
                [left + unit(180), top, unit(170), body],
                &state,
                if hit { RED } else { MUTED },
                1.0,
            );
        }
        if let Some(status) = p.support {
            self.rect([left, y + unit(264), inner, 2], EDGE, 1.0);
            let label = if p.nav.enabled {
                let row = nav::target_row(bounds, 2);
                if nav::inside(row, cursor) {
                    self.rect(row, [40, 65, 71], 1.);
                }
                format!("3   {}  {}", s.text("KW:SIDE"), s.text("KW:SUPPORT"))
            } else {
                format!("{}  {}", s.text("KW:SIDE"), s.text("KW:SUPPORT"))
            };
            let (key, color) = match status {
                Support::Active => ("KW:OPEN", GOLD),
                Support::Done => ("KW:DONE", GREEN),
                Support::Missed => ("KW:MISSED", MUTED),
            };
            self.line(
                [left, y + unit(282), unit(220), unit(24)],
                &label,
                GOLD,
                0.0,
            );
            self.line(
                [left + unit(220), y + unit(282), unit(130), unit(24)],
                &s.text(key),
                color,
                1.0,
            );
        }
        if p.nav.enabled {
            let (details, ready) =
                nav::tracker_buttons(bounds, p.support.is_some(), p.ready_target().is_some());
            self.button(details, &s.text("KW:DETAILS"), cursor, false);
            if let Some(rect) = ready {
                self.button(rect, &s.text("KW:READY"), cursor, true);
            }
        }
    }
}

pub(crate) fn draw(
    platform: &PlatformState,
    renderer: &RendererState,
    screen: &GameScreen,
    view: PresentationMatch<'_>,
    strings: &Strings,
    settings: &RetailOptionsProfile,
    show_dispatches: bool,
    picture: &mut Option<(nav::Intel, BoxPx)>,
    fill: &mut Vec<SpriteInstance>,
    text: &mut Vec<SpriteInstance>,
) {
    let Some(p) = view.match_presentation.effects().mission_progress else {
        return;
    };
    if *screen != GameScreen::InGame || view.menu_open() {
        return;
    }
    let duration = if p.duration % 60 == 0 {
        strings
            .text("KW:MINUTES")
            .replace("{n}", &(p.duration / 60).to_string())
    } else {
        strings
            .text("KW:SECONDS")
            .replace("{n}", &p.duration.to_string())
    };
    let mut panel = Panel {
        font: &renderer.bit_font,
        strings,
        cam: [view.input.camera_x(), view.input.camera_y()],
        fill,
        text,
    };
    let w = renderer.render_width(screen) as i32;
    let h = renderer.render_height(screen) as i32;
    let (cx, cy) = view.input.cursor_position();
    let cursor = (cx as i32, cy as i32);
    if p.waiting && p.nav.introductions {
        let kind = nav::Intel::Guard;
        let plate = nav::Plate::new(kind, w, h);
        panel.rect([0, 0, w, h], DARK, 0.65);
        panel.plate(&plate, kind, &duration, true, cursor);
        *picture = Some((kind, plate.image()));
    } else if p.waiting {
        panel.briefing(
            renderer.render_width(screen) as i32,
            renderer.render_height(screen) as i32,
            &duration,
            view.input.cursor_position(),
        );
    } else {
        let (x, y, w, h) = crate::app::input::camera::tactical_viewport_px(
            platform,
            renderer,
            screen,
            view.match_presentation.sidebar_layout_spec(),
            settings,
        );
        let viewport = [x as i32, y as i32, w as i32, h as i32];
        if p.nav.details {
            panel.book(
                renderer.render_width(screen) as i32,
                renderer.render_height(screen) as i32,
                p,
                &duration,
                cursor,
            );
            return;
        }
        let intro = p.nav.visit.and_then(|visit| {
            let kind = visit.intel()?;
            let plate = nav::Plate::new(kind, renderer.render_width(screen) as i32, renderer.render_height(screen) as i32);
            Some((kind, plate, visit.ready()))
        });
        let occupied = intro.as_ref().map(|(_, plate, _)| plate.panel);
        let dispatches = if show_dispatches {
            let height = occupied.map_or(viewport[3], |card| (card[1] - viewport[1] - 8).max(0));
            panel.dispatches(viewport, view.messages.messages(), height)
        } else {
            None
        };
        if p.nav.enabled && p.triggered.is_none() {
            panel.field(viewport, view, p, dispatches, occupied);
            panel.radar(platform, renderer, screen, view, settings, p);
            if p.nav.visit.is_none() { panel.garrison(viewport,view,p,cursor); }
        }
        panel.tracker(viewport, p, &duration, cursor);
        if let Some((kind, plate, ready)) = intro {
            panel.plate(&plate, kind, &duration, ready, cursor);
            *picture = Some((kind, plate.image()));
        }
    }
}
