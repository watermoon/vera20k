//! One pre-battle briefing and the two first-contact plates.
use super::*;
use nav::{Intel, Plate};

impl Panel<'_> {
    pub(super) fn plate(
        &mut self,
        layout: &Plate,
        kind: Intel,
        duration: &str,
        ready: bool,
        cursor: Point,
    ) {
        let s = self.strings;
        let at = |x, y, w, h| layout.at(x, y, w, h);
        let [x, y, w, h] = layout.panel;
        let guard = kind == Intel::Guard;
        self.rect(layout.panel, EDGE, 1.);
        self.rect([x + 2, y + 2, w - 4, h - 4], DARK, 1.);
        self.rect([x, y, w, 4], if guard { GOLD } else { RED }, 1.);
        if guard {
            self.line(at(42, 36, 660, 52), &s.text("KW:TITLE"), GOLD, 0.);
            self.line(at(44, 103, 662, 28), &s.text("KW:DATE"), MUTED, 0.);
            self.line(at(43, 637, 665, 30), &s.text("KW:GUARD_RIFLE"), WHITE, 0.);
            self.line(at(43, 692, 665, 30), &s.text("KW:GUARD_GUN"), WHITE, 0.);
            self.rect(at(738, 43, 2, 700), EDGE, 1.);
            for (top, key) in [(46, "KW:BACKGROUND"), (91, "KW:BACKGROUND2")] {
                self.line(at(772, top, 652, 30), &s.text(key), WHITE, 0.);
            }
            for top in [149, 413] {
                self.rect(at(772, top, 652, 2), EDGE, 1.);
            }
            for (top, key, ink) in [
                (177, "KW:OWN", GOLD),
                (293, "KW:SECTOR", GOLD),
                (441, "KW:VICTORY", GREEN),
                (494, "KW:DEFEAT", RED),
            ] {
                self.line(at(772, top, 86, 30), &s.text(key), ink, 0.);
            }
            for (top, key, ink) in [
                (177, "KW:REGIMENT", WHITE),
                (220, "KW:ROSTER", GOLD),
                (293, "KW:POSITIONS", WHITE),
                (336, "KW:POSITIONS2", WHITE),
                (441, "KW:WIN_RULE", GREEN),
                (494, "KW:ANY", RED),
                (535, "KW:BRIDGE_RULE", WHITE),
                (576, "KW:GATE_RULE", WHITE),
                (617, "KW:FALLEN_RULE", WHITE),
            ] {
                self.line(
                    at(875, top, 552, 30),
                    &s.text(key).replace("{duration}", duration),
                    ink,
                    0.,
                );
            }
        } else {
            let (title, wave, fact, tip) = match kind {
                Intel::Rifle => (
                    "KW:RIFLE_TITLE",
                    "KW:RIFLE_WAVE",
                    "KW:RIFLE_FACT",
                    "KW:RIFLE_TIP",
                ),
                Intel::Gun => ("KW:GUN_TITLE", "KW:GUN_WAVE", "KW:GUN_FACT", "KW:GUN_TIP"),
                Intel::Guard => unreachable!(),
            };
            self.line(at(30, 24, 65, 30), &s.text("KW:THREAT"), RED, 0.);
            self.line(at(112, 20, 465, 36), &s.text(title), GOLD, 0.);
            self.line(at(31, 64, 550, 24), &s.text(wave), MUTED, 0.);
            self.line(at(31, 487, 550, 29), &s.text(fact), WHITE, 0.);
            self.line(at(31, 532, 550, 29), &s.text(tip), GREEN, 0.);
        }
        let button = layout.button();
        let color = if !ready {
            EDGE
        } else if nav::inside(button, cursor) {
            WHITE
        } else {
            GOLD
        };
        self.rect(button, color, 1.);
        let [a, b, bw, bh] = button;
        self.line(
            [a, b + bh / 4, bw, bh / 2],
            &s.text(if guard { "KW:BEGIN" } else { "KW:INTEL_OK" }),
            if ready { DARK } else { WHITE },
            0.5,
        );
    }
}
