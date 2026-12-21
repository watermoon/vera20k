//! One pre-battle briefing and the two first-contact plates.
use super::*;
use nav::{Intel, Plate};

// Right column between the context and objective dividers. Old missions still
// use the single-force layout if the comparison is absent or incomplete.
type ForceRow = (BoxPx, &'static str, Color);

fn force_rows(has_label: impl Fn(&str) -> bool) -> &'static [ForceRow] {
    if ["KW:OPPONENT", "KW:ENEMY_ROSTER", "KW:ENEMY_ARMS"].into_iter().all(has_label) {
        &[
            ([772, 164, 652, 26], "KW:REGIMENT", MUTED),
            ([772, 208, 86, 30], "KW:OWN", GREEN),
            ([875, 208, 549, 29], "KW:ROSTER", WHITE),
            ([772, 252, 86, 30], "KW:OPPONENT", RED),
            ([875, 252, 549, 29], "KW:ENEMY_ROSTER", WHITE),
            ([875, 291, 549, 25], "KW:ENEMY_ARMS", MUTED),
            ([772, 330, 86, 30], "KW:SECTOR", GOLD),
            ([875, 330, 549, 30], "KW:POSITIONS", WHITE),
            ([875, 367, 549, 30], "KW:POSITIONS2", WHITE),
        ]
    } else {
        &[
            ([772, 177, 86, 30], "KW:OWN", GOLD),
            ([875, 177, 552, 30], "KW:REGIMENT", WHITE),
            ([875, 220, 552, 30], "KW:ROSTER", GOLD),
            ([772, 293, 86, 30], "KW:SECTOR", GOLD),
            ([875, 293, 552, 30], "KW:POSITIONS", WHITE),
            ([875, 336, 552, 30], "KW:POSITIONS2", WHITE),
        ]
    }
}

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
            let rows = force_rows(|key| {
                s.table().and_then(|t| t.get(key)).is_some_and(|v| !v.trim().is_empty())
            });
            for &([x, y, width, height], key, ink) in rows {
                self.line(at(x, y, width, height), &s.text(key), ink, 0.);
            }
            for (top, key, ink) in [
                (441, "KW:VICTORY", GREEN),
                (494, "KW:DEFEAT", RED),
            ] {
                self.line(at(772, top, 86, 30), &s.text(key), ink, 0.);
            }
            for (top, key, ink) in [
                (441, "KW:WIN_RULE", GREEN),
                (494, "KW:ANY", WHITE),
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

#[cfg(all(test, tests_app_presentation))]
mod tests {
    use super::*;

    #[test]
    fn comparison_requires_all_three_labels_and_keeps_old_maps_readable() {
        let full = ["KW:OPPONENT", "KW:ENEMY_ROSTER", "KW:ENEMY_ARMS"];
        for missing in full {
            let rows = force_rows(|key| key != missing);
            assert!(rows.iter().any(|(_, key, _)| *key == "KW:ROSTER"));
            assert!(!rows.iter().any(|(_, key, _)| full.contains(key)));
        }
        let rows = force_rows(|_| true);
        for key in full {
            assert_eq!(rows.iter().filter(|(_, k, _)| *k == key).count(), 1);
        }
    }

    #[test]
    fn briefing_rows_stay_between_dividers_at_each_resolution() {
        for (w, h) in [(1920, 1080), (2560, 1440), (3840, 2160), (3440, 1440)] {
            let layout = Plate::new(Intel::Guard, w, h);
            for enabled in [true, false] {
                let mut used = Vec::new();
                for &([x, y, width, height], _, _) in force_rows(|_| enabled) {
                    let rect = layout.at(x, y, width, height);
                    assert!(rect[0] >= layout.at(772, 0, 0, 0)[0]);
                    assert!(rect[0] + rect[2] <= layout.at(1427, 0, 0, 0)[0] + 1);
                    assert!(rect[1] >= layout.at(0, 151, 0, 0)[1]);
                    assert!(rect[1] + rect[3] < layout.at(0, 413, 0, 0)[1]);
                    assert!(used.iter().all(|&other| !nav::overlap(other, rect)));
                    used.push(rect);
                }
            }
        }
    }
}
