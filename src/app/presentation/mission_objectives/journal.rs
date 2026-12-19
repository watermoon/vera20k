//! The journal and input handler share one scaled set of button rectangles.
use super::*;

fn clock(seconds: u32) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

impl Panel<'_> {
    pub(super) fn button(&mut self, rect: BoxPx, label: &str, cursor: Point, primary: bool) {
        let hot = nav::inside(rect, cursor);
        let [x, y, w, h] = rect;
        let fg = if primary || hot { DARK } else { GOLD };
        let bg = if hot {
            WHITE
        } else if primary {
            GOLD
        } else {
            [45, 68, 73]
        };
        self.rect(rect, bg, 1.);
        self.line([x + 4, y + h / 5, w - 8, h * 3 / 5], label, fg, 0.5);
    }

    pub(super) fn book(
        &mut self,
        w: i32,
        h: i32,
        p: MissionProgress,
        duration: &str,
        cursor: Point,
    ) {
        let s = self.strings;
        let book = Book::new(w, h);
        let [x, y, bw, bh] = book.bounds;
        self.rect([0, 0, w, h], DARK, 0.60);
        self.rect(book.bounds, GOLD, 1.);
        self.rect([x + 2, y + 2, bw - 4, bh - 4], DARK, 1.);
        let title = format!("{}   ·   {}", s.text("KW:TITLE"), s.text("KW:DETAILS"));
        self.line(book.at(40, 28, 635, 40), &title, GOLD, 0.);
        self.line(book.at(676, 36, 160, 25), &s.text("KW:PAUSED"), MUTED, 1.);
        self.rect(book.at(40, 86, 800, 2), EDGE, 1.);
        let goal = s.text("KW:WIN_RULE").replace("{duration}", duration);
        let left = if p.triggered == Some(Condition::Held) {
            s.text("KW:TRIGGERED")
        } else {
            s.text("KW:LEFT").replace("{time}", &clock(p.remaining))
        };
        self.line(
            book.at(40, 101, 545, 29),
            &format!("{}   {goal}", s.text("KW:VICTORY")),
            GREEN,
            0.,
        );
        self.line(book.at(577, 101, 261, 29), &left, GREEN, 1.);
        let locate = s.text("KW:LOCATE");
        for (i, condition, rule) in [
            (0, Condition::Bridge, "KW:BRIDGE_RULE"),
            (1, Condition::Gate, "KW:GATE_RULE"),
        ] {
            let top = 148 + 79 * i as i32;
            let failed = p.triggered == Some(condition);
            let status = if failed { "KW:TRIGGERED" } else { "KW:SAFE" };
            let text = format!(
                "{}   {}   ·   {}",
                i + 1,
                s.text(if i == 0 { "KW:SITE1" } else { "KW:SITE2" }),
                s.text(status)
            );
            self.line(
                book.at(40, top, 650, 27),
                &text,
                if failed { RED } else { WHITE },
                0.,
            );
            self.line(
                book.at(78, top + 32, 608, 23),
                &format!("{}    {}", s.text("KW:DEFEAT"), s.text(rule)),
                MUTED,
                0.,
            );
            if p.triggered.is_none() && p.nav.sites[i].is_some() {
                self.button(book.locate(i), &locate, cursor, false);
            }
        }
        let fallen = p.triggered == Some(Condition::Fallen);
        let troops = if fallen {
            s.text("KW:TRIGGERED")
        } else {
            s.text("KW:ALIVE").replace("{n}", &p.defenders.to_string())
        };
        self.line(
            book.at(40, 311, 795, 26),
            &format!(
                "{}    {}     ·    {troops}",
                s.text("KW:DEFEAT"),
                s.text("KW:FALLEN_RULE")
            ),
            if fallen { RED } else { WHITE },
            0.,
        );
        self.rect(book.at(40, 360, 800, 2), EDGE, 1.);
        if let Some(status) = p.support {
            let (key, color) = match status {
                Support::Active => ("KW:OPEN", GOLD),
                Support::Done => ("KW:DONE", GREEN),
                Support::Missed => ("KW:MISSED", MUTED),
            };
            let mut heading = format!("3   {}   ·   {}", s.text("KW:SITE3"), s.text(key));
            if let Some(end) = p.nav.closing {
                let active = status == Support::Active;
                let cutoff = p.duration.saturating_sub(end);
                let t = if active {
                    p.remaining.saturating_sub(cutoff)
                } else {
                    cutoff
                };
                heading.push_str("     ");
                heading.push_str(
                    &s.text(if active { "KW:WINDOW" } else { "KW:CUTOFF" })
                        .replace("{time}", &clock(t)),
                );
            }
            self.line(book.at(40, 379, 650, 28), &heading, color, 0.);
            self.line(
                book.at(78, 417, 614, 24),
                &s.text("KW:NORTH_RULE"),
                WHITE,
                0.,
            );
            self.line(
                book.at(78, 452, 700, 23),
                &s.text("KW:NORTH_REWARD"),
                MUTED,
                0.,
            );
            if p.triggered.is_none() && p.nav.sites[2].is_some() {
                self.button(book.locate(2), &locate, cursor, false);
            }
        } else {
            self.line(
                book.at(40, 402, 798, 30),
                &format!("{}    {}", s.text("KW:DEFEAT"), s.text("KW:ANY")),
                RED,
                0.,
            );
        }
        self.button(book.close(), &s.text("KW:RETURN"), cursor, true);
    }
}
