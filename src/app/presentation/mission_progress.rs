//! Read-only progress for a timed defence. The simulation alone decides the outcome.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    Held,
    Bridge,
    Gate,
    Fallen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    Active,
    Done,
    Missed,
}

pub fn support(open: bool, done: bool, closed: bool) -> Option<Support> {
    if done {
        Some(Support::Done)
    } else if closed {
        Some(Support::Missed)
    } else if open {
        Some(Support::Active)
    } else {
        None
    }
}

/// The reinforcement trigger places the whole squad on the entrance cell.
/// Post its report once the new sprites have begun to spread, before the
/// mission clock shows the next second. The visit itself remains fully frozen.
#[derive(Default)]
pub struct EntryReport(Option<(u64, String)>);

impl EntryReport {
    pub fn stage(&mut self, tick: u64, effects: &mut Vec<crate::sim::trigger_runtime::TriggerEffect>) {
        use crate::sim::trigger_runtime::TriggerEffect;
        if self.0.is_none() && let Some(index) = effects.iter().position(|effect| {
            matches!(effect, TriggerEffect::LocalizedMessage { csf_label }
                if csf_label.strip_prefix("KW:MAJOR").and_then(super::mission_navigation::wave_entry).is_some())
        }) && let TriggerEffect::LocalizedMessage { csf_label } = effects.remove(index) {
            self.0 = Some((tick.saturating_add(12), csf_label));
        }
        if self.0.as_ref().is_some_and(|(due, _)| tick >= *due)
            && let Some((_, csf_label)) = self.0.take()
        {
            effects.push(TriggerEffect::LocalizedMessage { csf_label });
        }
    }
}

pub struct Briefing {
    pub panel: [i32; 4],
    pub button: [i32; 4],
}

impl Briefing {
    pub fn new(w: i32, h: i32) -> Self {
        let width = 700.min((w - 24).max(1));
        let height = 480.min((h - 24).max(1));
        let y = (h - height) / 2;
        let bw = 300.min(width * 2 / 3);
        Self {
            panel: [(w - width) / 2, y, width, height],
            button: [(w - bw) / 2, y + height * 79 / 100, bw, height * 14 / 100],
        }
    }

    pub fn hit(&self, x: i32, y: i32) -> bool {
        let [left, top, w, h] = self.button;
        (left..left + w).contains(&x) && (top..top + h).contains(&y)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MissionProgress {
    pub nav: super::mission_navigation::Navigation,
    pub waiting: bool,
    pub support: Option<Support>,
    pub deployment: Option<(u32, u32)>,
    pub duration: u32,
    pub remaining: u32,
    pub defenders: u32,
    pub triggered: Option<Condition>,
}

impl MissionProgress {
    pub fn new(duration: u32, defenders: u32) -> Self {
        Self {
            nav: Default::default(),
            waiting: true,
            support: None,
            deployment: None,
            duration,
            remaining: duration,
            defenders,
            triggered: None,
        }
    }

    pub fn begin(&mut self) -> bool {
        let fresh = std::mem::take(&mut self.waiting);
        if fresh && self.nav.enabled {
            self.nav.begin_opening();
        }
        fresh
    }

    pub fn paused(&self) -> bool {
        self.waiting || self.nav.details || self.nav.opening_active() || self.nav.visit.is_some()
    }

    /// Opt in by the delivered scenario message, never by translated text,
    /// a rounded clock, or a snapshot of objectives restored from a save.
    pub fn visit_report(&mut self, key: &str, home: (f32, f32)) -> bool {
        if !self.nav.enabled || self.triggered.is_some() {
            return false;
        }
        if self.nav.visit.is_none() && self.paused() {
            return false;
        }
        use super::mission_navigation::Visit;
        let plan = self.nav.plan;
        let mut intro = None;
        let waypoint = match key {
            "KW:RAIL" | "KW:HELD" | "KW:RAILEND" => plan.sites[2],
            _ => {
                let Some((signal, visit)) = super::mission_navigation::Signal::from_plan(key, plan) else {
                    return false;
                };
                log::info!("Mission signal report={key} visit={visit}");
                // A regular update must not displace a tour already in progress.
                if visit || self.nav.visit.is_none_or(|v| v.waypoint == plan.sites[2]) {
                    self.nav.signal = Some(signal);
                }
                if !visit {
                    return false;
                }
                if self.nav.introductions {
                    intro = signal.wave.and_then(|wave| plan.intel(wave));
                }
                signal.waypoint
            }
        };
        if let Some(visit) = self.nav.visit.as_mut() {
            if visit.waypoint == waypoint || visit.next.is_some() {
                return false;
            }
            visit.next = Some(waypoint);
            visit.next_intro = intro;
            return true;
        }
        let mut visit = Visit::new(waypoint, home);
        visit.introduction = intro;
        self.nav.visit = Some(visit);
        true
    }

    /// Pin the stage on press so a delayed input can never skip two stages.
    pub fn ready_target(&self) -> Option<bool> {
        let (warning, attack) = self.deployment?;
        if !self.nav.enabled
            || self.paused()
            || self.triggered.is_some()
            || self.nav.opening.as_ref().is_some_and(|o| !o.finished())
        {
            return None;
        }
        let elapsed = self.duration.saturating_sub(self.remaining);
        (elapsed < attack).then_some(elapsed >= warning)
    }

    pub fn filled(&self, width: i32) -> i32 {
        let elapsed = self.duration.saturating_sub(self.remaining);
        (u64::from(elapsed) * width.max(0) as u64 / u64::from(self.duration.max(1))) as i32
    }

    pub fn observe(&mut self, frames: Option<i32>, defenders: u32, report: Option<&str>) {
        if self.triggered.is_some() {
            return;
        }
        self.defenders = defenders;
        // The countdown stops being visible on the very tick that accepts a win.
        // Never derive a result from a rounded clock or the set of on-map units.
        if let Some(left) = frames {
            self.remaining = (left.max(0) as u32).div_ceil(15);
            // Timer initialization and map reveal share the opening trigger.
            // Before it commits the battlefield is still covered by shroud.
            if let Some(opening) = self.nav.opening.as_mut() {
                opening.map_ready();
            }
        }
        self.triggered = match report {
            Some("KW:HELDWIN") => {
                self.remaining = 0;
                Some(Condition::Held)
            }
            Some("KW:BRIDGE") => Some(Condition::Bridge),
            Some("KW:GATE") => Some(Condition::Gate),
            Some("KW:FALLEN") => Some(Condition::Fallen),
            _ => None,
        };
        if self.triggered.is_some() {
            self.nav.visit = None;
            self.nav.signal = None;
        }
    }
}

#[cfg(all(test, tests_app_presentation))]
mod tests {
    use super::*;

    fn briefing() -> MissionProgress {
        let mut p = MissionProgress::new(900, 20);
        p.nav.enabled = true;
        p.nav.bridgehead = Some([48000, 52864, 0]);
        for (i, x) in [47488, 50560].into_iter().enumerate() {
            p.nav.sites[i] = Some(super::super::mission_navigation::Area::read(
                [x, 52864, 0],
                1,
                |_, _| true,
            ));
        }
        p
    }

    #[test]
    fn reports_pause_once_without_losing_the_home_or_advancing_deployment() {
        let mut p = briefing();
        p.waiting = false;
        p.deployment = Some((132, 150));
        p.observe(Some(768 * 15), 20, None);
        for (label, waypoint) in [
            ("KW:MAJOR01_65", 65), ("KW:MAJOR05_62", 62), ("KW:MAJOR10_61", 61),
            ("KW:RAIL", 54), ("KW:HELD", 54), ("KW:RAILEND", 54),
        ] {
            let home = (9.5, 21.25);
            assert!(p.visit_report(label, home));
            assert!(p.paused());
            assert_eq!(p.ready_target(), None);
            assert!(!p.visit_report(label, (0., 0.)));
            assert_eq!(p.nav.visit.unwrap().home, home);
            assert_eq!(p.nav.visit.unwrap().waypoint, waypoint);
            assert_eq!(p.remaining, 768);
            p.nav.visit = None;
            assert_eq!(p.ready_target(), Some(true));
        }
        for key in ["KW:START", "KW:POST", "KW:ORDERS", "KW:HELDWIN", ""] {
            assert!(!p.visit_report(key, (1., 2.)));
        }
        assert!(p.visit_report("KW:MAJOR10_61", (2., 4.)));
        p.observe(None, 17, Some("KW:GATE"));
        assert!(p.nav.visit.is_none());
        assert!(p.nav.signal.is_none());
        assert!(!p.visit_report("KW:EAST", (0., 0.)));
        assert_eq!(p.triggered, Some(Condition::Gate));
    }

    #[test]
    fn malformed_major_label_does_not_delay_unrelated_messages() {
        use crate::sim::trigger_runtime::TriggerEffect;
        let mut queue = EntryReport::default();
        let mut effects = vec![TriggerEffect::LocalizedMessage { csf_label: "KW:MAJOR_TITLE".into() }];
        queue.stage(1, &mut effects);
        assert_eq!(effects.len(), 1);
    }

    #[test]
    fn entry_report_waits_for_visible_reinforcements_before_freezing_the_world() {
        use crate::sim::trigger_runtime::TriggerEffect;
        let mut queue = EntryReport::default();
        let message = |label: &str| TriggerEffect::LocalizedMessage { csf_label: label.into() };
        let mut effects = vec![message("KW:WAVE02_61"), message("KW:MAJOR10_61")];
        queue.stage(140, &mut effects);
        assert_eq!(effects.len(), 1);
        assert!(matches!(&effects[0], TriggerEffect::LocalizedMessage { csf_label } if csf_label == "KW:WAVE02_61"));
        effects.clear();
        queue.stage(140, &mut effects);
        queue.stage(151, &mut effects);
        assert!(effects.is_empty());
        queue.stage(152, &mut effects);
        assert!(matches!(&effects[0], TriggerEffect::LocalizedMessage { csf_label } if csf_label == "KW:MAJOR10_61"));
        effects.clear();
        queue.stage(153, &mut effects);
        assert!(effects.is_empty());
    }

    #[test]
    fn regular_reports_leave_camera_and_orders_alone_even_at_a_major_entry() {
        let mut p = briefing();
        p.waiting = false;
        for key in [
            "KW:EAST", "KW:BANK", "KW:WEST", "KW:LAST",
            "KW:WAVE02_61", "KW:WAVE03_62", "KW:WAVE04_61",
            "KW:WAVE06_61", "KW:WAVE07_62", "KW:WAVE08_61", "KW:WAVE09_62",
            "KW:WAVE11_62",
        ] {
            assert!(!p.visit_report(key, (12., 33.)), "{key}");
            assert!(!p.paused());
            let signal = p.nav.signal.unwrap();
            if let Some(label) = key.strip_prefix("KW:WAVE") {
                assert_eq!(signal.wave, Some(label[..2].parse().unwrap()));
                assert_eq!(signal.waypoint, label[3..].parse::<i32>().unwrap());
            } else {
                assert!(signal.wave.is_none());
            }
        }
        for bad in ["KW:MAJOR00_61", "KW:MAJOR10", "KW:MAJOR10_99", "KW:MAJOR1_61", "KW:MAJOR01_65_"] {
            assert!(!p.visit_report(bad, (0., 0.)));
        }
        assert!(p.visit_report("KW:MAJOR10_61", (12., 33.)));
        assert!(!p.visit_report("KW:WAVE11_62", (0., 0.)));
        assert_eq!(p.nav.visit.unwrap().next, None);
    }

    #[test]
    fn simultaneous_support_and_attack_do_not_lose_a_stop_or_the_original_view() {
        let mut p = briefing();
        let home = (-230.5, 514.25);
        assert!(!p.visit_report("KW:RAIL", home));
        p.waiting = false;
        assert!(!p.visit_report("KW:WAVE99", home));
        assert!(p.visit_report("KW:HELD", home));
        assert_eq!(p.nav.focus(), Some(2));
        assert!(!p.visit_report("KW:WAVE02_61", (0., 0.)));
        assert!(p.nav.visit.unwrap().next.is_none());
        assert!(p.visit_report("KW:MAJOR10_61", (0., 0.)));
        let mut visit = p.nav.visit.unwrap();
        assert_eq!(visit.waypoint, 54);
        for t in [0, 650, 2650, 3300] {
            visit.step(t, (12., 40.));
        }
        p.nav.visit = visit.continuation();
        assert!(p.paused());
        let second = p.nav.visit.unwrap();
        assert_eq!(second.home, home);
        assert_eq!(second.waypoint, 61);
        p.observe(None, 0, Some("KW:FALLEN"));
        assert!(!p.paused());
    }

    #[test]
    fn first_contacts_wait_for_explicit_confirmation_and_other_visits_return_automatically() {
        use super::super::mission_navigation::{Intel, Phase};
        for (key, intro) in [
            ("KW:MAJOR01_65", Some(Intel::Rifle)),
            ("KW:MAJOR05_62", Some(Intel::Gun)),
            ("KW:MAJOR10_61", None), ("KW:RAIL", None),
        ] {
            let mut p = briefing();
            p.nav.introductions = true;
            p.waiting = false;
            let home = (23., 82.);
            let target = (85., 11.);
            assert!(p.visit_report(key, home));
            let v = p.nav.visit.as_mut().unwrap();
            assert!(!v.confirm());
            v.step(0, target);
            v.step(650, target);
            assert_eq!(v.intel(), intro);
            v.step(2649, target);
            assert!(!v.confirm());
            v.step(2650, target);
            if intro.is_some() {
                assert!(v.ready());
                assert_eq!(v.step(90500, target), target);
                assert_eq!(v.phase, Phase::Hold);
                assert!(v.confirm());
                assert!(!v.confirm());
            }
            assert_eq!(v.phase, Phase::Return);
            v.step(90501, target);
            assert_eq!(v.step(91151, target), home);
            assert_eq!(v.phase, Phase::Done);
        }
    }

    #[test]
    fn signals_expire_in_simulation_time_and_never_reveal_a_lost_target() {
        let mut p = briefing();
        p.waiting = false;
        p.visit_report("KW:WAVE11_62", (0., 0.));
        let mut s = p.nav.signal.unwrap();
        assert_eq!(s.wave, Some(11));
        let entrance = [100, 100, 0];
        let soldier = [102, 111, 22];
        s.update(None, Some(entrance));
        assert_eq!(s.coord, Some(entrance));
        s.update(Some(soldier), Some(entrance));
        assert_eq!(s.coord, Some(soldier));
        s.update(None, Some(entrance));
        assert_eq!(s.coord, None);
        for _ in 3..75 {
            assert!(s.update(Some(soldier), None));
        }
        assert!(!s.update(Some(soldier), None));
    }

    #[test]
    fn ready_is_only_available_during_active_deployment() {
        let mut p = briefing();
        p.deployment = Some((132, 150));
        assert_eq!(p.ready_target(), None);
        assert!(p.begin());
        assert_eq!(p.ready_target(), None);
        p.observe(Some(13500), 20, None);
        assert_eq!(p.ready_target(), None);
        p.nav.opening.as_mut().unwrap().skip();
        assert_eq!(p.ready_target(), Some(false));
        p.nav.details = true;
        assert_eq!(p.ready_target(), None);
        p.nav.details = false;
        p.observe(Some(768 * 15 + 1), 20, None);
        assert_eq!(p.ready_target(), Some(false));
        p.observe(Some(768 * 15), 20, None);
        assert_eq!(p.ready_target(), Some(true));
        p.observe(Some(750 * 15 + 1), 20, None);
        assert_eq!(p.ready_target(), Some(true));
        p.observe(Some(750 * 15), 20, None);
        assert_eq!(p.ready_target(), None);
        p.observe(Some(790 * 15), 0, Some("KW:FALLEN"));
        assert_eq!(p.ready_target(), None);
        assert_eq!(MissionProgress::new(900, 20).ready_target(), None);
    }

    #[test]
    fn opening_holds_both_defences_and_returns_before_time_can_advance() {
        let mut p = briefing();
        assert!(p.begin());
        // The map's initial action reveals the objectives and installs the timer.
        assert!(!p.paused());
        assert_eq!(p.nav.focus(), None);
        p.observe(Some(13500), 20, None);
        assert!(p.paused());
        let mut camera = vec![];
        for t in [0, 1999, 2350, 2700, 4699, 5000, 5299, 5300] {
            let scene = p.nav.opening.as_mut().unwrap();
            let coord = scene.step(t);
            camera.push((coord[0], scene.focus()));
            assert_eq!(p.paused(), t < 5300);
            assert_eq!(p.remaining, 900);
        }
        assert_eq!(
            camera,
            [
                (47488, Some(0)),
                (47488, Some(0)),
                (49024, None),
                (50560, Some(1)),
                (50560, Some(1)),
                (49280, None),
                (48000, None),
                (48000, None)
            ]
        );
        assert!(!p.begin());
        assert!(!p.paused());
        assert!(p.nav.visit.is_none());
    }

    #[test]
    fn skipping_at_any_stage_releases_the_clock_and_ignores_only_the_startup_jump() {
        for t in [0, 500, 2200, 3200, 5050] {
            let mut p = briefing();
            p.begin();
            p.observe(Some(13500), 20, None);
            let scene = p.nav.opening.as_mut().unwrap();
            scene.step(0);
            scene.step(t);
            scene.skip();
            assert!(!p.paused());
            assert_eq!(p.nav.focus(), None);
            assert!(p.nav.owns_home_jump(1, [48000, 52864, 0]));
            assert!(!p.nav.owns_home_jump(2, [48000, 52864, 0]));
            assert!(!p.nav.owns_home_jump(1, [50560, 52864, 0]));
        }
    }

    #[test]
    fn a_skip_before_the_first_commit_is_not_rearmed_by_the_map() {
        let mut p = briefing();
        p.begin();
        p.nav.opening.as_mut().unwrap().skip();
        p.observe(Some(13500), 20, None);
        assert!(!p.paused());
        assert_eq!(p.nav.focus(), None);
        assert!(p.nav.owns_home_jump(1, [48000, 52864, 0]));
    }

    #[test]
    fn restored_or_incomplete_maps_do_not_lock_the_camera() {
        let mut p = briefing();
        p.waiting = false;
        assert!(!p.begin());
        assert!(!p.paused());
        assert!(!p.nav.owns_home_jump(1, [48000, 52864, 0]));
        for missing in 0..3 {
            let mut p = briefing();
            if missing == 2 {
                p.nav.bridgehead = None;
            } else {
                p.nav.sites[missing] = None;
            }
            assert!(p.begin());
            assert!(!p.paused());
        }
    }

    #[test]
    fn background_time_and_uptime_wrap_do_not_skip_a_stop() {
        let mut p = briefing();
        p.begin();
        p.observe(Some(13500), 20, None);
        let scene = p.nav.opening.as_mut().unwrap();
        scene.step(u32::MAX - 1998);
        scene.step(0);
        assert_eq!(scene.focus(), Some(0));
        scene.suspend();
        scene.step(8000);
        assert_eq!(scene.focus(), Some(0));
        scene.step(8701);
        assert_eq!(scene.focus(), Some(1));
    }

    #[test]
    fn only_a_fresh_start_needs_confirmation() {
        let mut p = MissionProgress::new(900, 20);
        assert!(p.waiting);
        assert!(p.begin());
        assert!(!p.begin());
        assert!(!p.waiting);
        assert!(MissionProgress::new(900, 20).waiting);
    }

    #[test]
    fn the_closing_event_does_not_erase_a_completed_side_objective() {
        assert_eq!(support(false, false, false), None);
        assert_eq!(support(true, false, false), Some(Support::Active));
        assert_eq!(support(true, false, true), Some(Support::Missed));
        assert_eq!(support(true, true, false), Some(Support::Done));
        assert_eq!(support(true, true, true), Some(Support::Done));
    }

    #[test]
    fn artwork_and_buttons_fit_and_leave_the_camera_target_clear() {
        use super::super::mission_navigation::{Intel, Plate};
        for (w, h) in [(1920, 1080), (2560, 1440), (3840, 2160), (3440, 1440)] {
            for kind in [Intel::Guard, Intel::Rifle, Intel::Gun] {
                let card = Plate::new(kind, w, h);
                let [x, y, width, height] = card.panel;
                assert!(x >= 0 && y >= 0 && x + width <= w && y + height <= h);
                if kind != Intel::Guard {
                    assert!(x + width < w * 42 / 100);
                }
                for [a, b, c, d] in [card.button(), card.image()] {
                    assert!(a >= x && b >= y && a + c <= x + width && b + d <= y + height);
                    assert!(c > 0 && d > 0);
                }
                assert!(card.image()[2] >= 500);
            }
        }
    }

    #[test]
    fn briefing_button_edges_and_progress_are_bounded() {
        for (w, h) in [(640, 480), (1024, 768), (1920, 1080)] {
            let layout = Briefing::new(w, h);
            let [x, y, bw, bh] = layout.button;
            assert!(layout.hit(x, y) && layout.hit(x + bw - 1, y + bh - 1));
            assert!(!layout.hit(x - 1, y) && !layout.hit(x + bw, y));
            assert!(!layout.hit(x, y - 1) && !layout.hit(x, y + bh));
            assert!(x > 0 && y > 0 && x + bw < w && y + bh < h);
        }
        let mut p = MissionProgress::new(900, 20);
        assert_eq!(p.filled(300), 0);
        p.observe(Some(450 * 15), 20, None);
        assert_eq!(p.filled(300), 150);
        p.observe(None, 20, Some("KW:HELDWIN"));
        assert_eq!(p.filled(300), 300);
        assert_eq!(MissionProgress::new(0, 20).filled(300), 0);
    }

    #[test]
    fn counts_up_to_the_next_second_without_claiming_victory_early() {
        let mut p = MissionProgress::new(900, 20);
        assert_eq!(p.remaining, 900);
        for (frames, expected) in [
            (13500, 900),
            (13499, 900),
            (13485, 899),
            (16, 2),
            (15, 1),
            (1, 1),
            (0, 0),
        ] {
            p.observe(Some(frames), 20, None);
            assert_eq!(p.remaining, expected);
            assert_eq!(p.triggered, None);
        }
        p.observe(None, 16, Some("KW:HELDWIN"));
        assert_eq!(p.triggered, Some(Condition::Held));
        assert_eq!(p.remaining, 0);
    }

    #[test]
    fn the_first_accepted_condition_freezes_the_clock_and_roster() {
        for (key, condition) in [
            ("KW:BRIDGE", Condition::Bridge),
            ("KW:GATE", Condition::Gate),
            ("KW:FALLEN", Condition::Fallen),
        ] {
            let mut p = MissionProgress::new(900, 20);
            let survivors = if condition == Condition::Fallen {
                0
            } else {
                11
            };
            p.observe(Some(451), survivors, Some(key));
            p.observe(Some(0), 0, Some("KW:HELDWIN"));
            assert_eq!(p.remaining, 31);
            assert_eq!(p.defenders, survivors);
            assert_eq!(p.triggered, Some(condition));
        }
    }

    #[test]
    fn an_absent_clock_or_the_side_mission_cannot_declare_a_result() {
        let mut p = MissionProgress::new(900, 20);
        p.observe(None, 20, Some("KW:HELD"));
        assert_eq!(p.remaining, 900);
        assert_eq!(p.defenders, 20);
        p.observe(Some(750), 1, None);
        p.observe(None, 1, None);
        assert_eq!(p.remaining, 50);
        assert_eq!(p.defenders, 1);
        assert_eq!(p.triggered, None);
    }
}
