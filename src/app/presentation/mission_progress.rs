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
            duration,
            remaining: duration,
            defenders,
            triggered: None,
        }
    }

    pub fn begin(&mut self) -> bool {
        let fresh = std::mem::take(&mut self.waiting);
        if fresh && self.nav.enabled {
            self.nav.tour.start(0);
        }
        fresh
    }

    pub fn paused(&self) -> bool {
        self.waiting || self.nav.details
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
    }
}

#[cfg(all(test, tests_app_presentation))]
mod tests {
    use super::*;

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
