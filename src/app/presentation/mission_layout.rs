//! Keep the mission report, the event and the live conditions visible together.

pub fn tracker_bounds([x, y, w, h]: [i32; 4], support: bool) -> [i32; 4] {
    let width = 390.min(w * 45 / 100).min(h * 60 / 100).max(1);
    let gap = (14 * width / 390).max(1);
    let rows = if support { 377 } else { 321 };
    [x + w - gap - width, y + gap, width, rows * width / 390]
}

pub struct Card {
    pub x: i32,
    pub y: i32,
    pub arrow_x: i32,
    pub below: bool,
}

pub fn place(
    [x, y, w, h]: [i32; 4],
    [tx, ty]: [i32; 2],
    [width, height]: [i32; 2],
    tracker: Option<[i32; 4]>,
) -> Card {
    let mut left = (tx - width / 2).clamp(x, (x + w - width).max(x));
    let mut below = ty - y < height + 30;
    let mut top = if below { ty + 30 } else { ty - 30 - height };
    if let Some([px, py, _, ph]) = tracker
        && left + width + 8 > px
        && top < py + ph + 8
    {
        let under = (ty + 30).max(py + ph + 8);
        if under + height <= y + h {
            below = true;
            top = under;
        } else {
            left = (px - width - 8).max(x);
        }
    }
    Card {
        x: left,
        y: top.clamp(y, (y + h - height).max(y)),
        arrow_x: tx.clamp(left, left + width.max(1) - 1),
        below,
    }
}

#[cfg(all(test, tests_app_presentation))]
mod tests {
    use super::*;

    #[test]
    fn the_centered_report_leaves_the_live_conditions_readable() {
        for (w, h) in [
            (472, 448),
            (632, 568),
            (856, 736),
            (1112, 688),
            (1368, 1120),
        ] {
            let target = [w / 2, h / 2];
            let width = 632.min(w - 8);
            let height = 156;
            let view = [0, 0, w, h];
            for support in [false, true] {
                let tracker = tracker_bounds(view, support);
                let [px, py, pw, ph] = tracker;
                assert!(px > 0 && py > 0 && px + pw < w && py + ph < h);
                let card = place(view, target, [width, height], Some(tracker));
                assert!(card.x + width <= px || card.y >= py + ph, "{w}x{h}");
                assert!(card.y + height <= h && card.x + width <= w);
                assert!(card.y > target[1] || card.y + height < target[1]);
            }
        }
    }

    #[test]
    fn stays_in_the_tactical_view_and_points_to_the_event() {
        for (x, y, w, h) in [(0, 0, 480, 400), (160, 32, 1120, 688), (0, 30, 1920, 1050)] {
            for (dx, dy) in [(0, 0), (w - 1, h - 1), (w / 2, h / 2), (w / 2, 14)] {
                let target = [x + dx, y + dy];
                let card = place([x, y, w, h], target, [320, 110], None);
                assert!(card.x >= x && card.x + 320 <= x + w);
                assert!(card.y >= y && card.y + 110 <= y + h);
                assert!(card.y > target[1] || card.y + 110 < target[1]);
                assert!(card.arrow_x >= card.x && card.arrow_x < card.x + 320);
                assert_eq!(card.below, dy < 140);
            }
        }
    }
}
