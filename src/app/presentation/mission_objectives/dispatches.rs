//! Present the existing timed messages at the objective tracker's body size.
use super::*;
use crate::render::bit_font::text_label_reveal;
use crate::ui::messages::Message;

impl Panel<'_> {
    pub(super) fn dispatches(&mut self, view: BoxPx, messages: &[Message], height_limit: i32) -> Option<BoxPx> {
        if messages.is_empty() {
            return None;
        }
        // Opening the side objective changes the tracker's height only.
        let [right, y, width, _] = super::super::mission_layout::tracker_bounds(view, false);
        let gap = y - view[1];
        let x = view[0] + gap;
        let height = body_height(width);
        let pad = (height / 2).max(2);
        let leading = (height / 4).max(1);
        let step = height + leading;
        let scale = height as f32 / self.font.cell_height();
        let available = right - gap - x - 2 * pad;
        let limit = (height_limit.min(view[3]) - 2 * gap - 2 * leading) / step;
        if available < height || limit < 1 {
            return None;
        }
        let measure = (available as f32 / scale).floor() as u32;
        let mut lines = Vec::new();
        for message in messages {
            // Wrap complete strings so the text stays put while typing. The reveal
            // counts UTF-16 units, including spaces discarded at a line break.
            let text = &message.text;
            let count = message.reveal_count();
            if (count as i32) < 0 {
                continue;
            }
            let layout = self.font.wrap_layout(text, measure);
            for span in layout.lines {
                let start = text[..span.start_byte].encode_utf16().count() as u32;
                if count > 0 && start >= count {
                    break;
                }
                let line = &text[span.start_byte..span.end_byte];
                if !line.is_empty() {
                    lines.push((line, start, count));
                }
            }
        }
        // Under an unusually large burst, keep the newest lines inside the map.
        let lines = &lines[lines.len().saturating_sub(limit as usize)..];
        let longest = lines
            .iter()
            .map(|(s, _, _)| self.font.text_width(s))
            .max()?;
        let w = ((longest as f32 * scale).ceil() as i32).min(available);
        let bounds = [x, y, w + 2 * pad, step * lines.len() as i32 + leading];
        self.rect(bounds, DARK, 0.97);
        for (i, &(line, start, count)) in lines.iter().enumerate() {
            let (glyphs, _) = self.font.build_text_path_a(
                line,
                (x + pad) as f32,
                (y + leading + i as i32 * step) as f32,
                scale,
                0.0,
                self.cam,
                start,
                text_label_reveal(count, WHITE),
            );
            self.text.extend(glyphs);
        }
        Some(bounds)
    }
}

#[cfg(all(test, tests_app_presentation))]
mod tests {
    use super::*;
    use crate::render::bit_font::tests::make_vector_test_font;
    use crate::ui::messages::{MessageList, MessagePost};

    fn post(list: &mut MessageList, text: &str, silent: bool) {
        let message = MessagePost {
            prefix: None,
            text,
            rgb: [0.0, 0.0, 0.4],
            timeout_ms: Some(1000),
            silent,
        };
        assert_eq!(list.add_message(&message, 0, &|_| 1).added, 1);
    }

    fn render(
        font: &BitFont,
        list: &MessageList,
        view: BoxPx,
        cam: [f32; 2],
    ) -> (Vec<SpriteInstance>, Vec<SpriteInstance>) {
        let mut fill = vec![];
        let mut text = vec![];
        let mut panel = Panel {
            font,
            strings: &Strings::new(None),
            cam,
            fill: &mut fill,
            text: &mut text,
        };
        panel.dispatches(view, list.messages(), view[3]);
        (fill, text)
    }

    #[test]
    fn intel_panel_limits_dispatch_rows_without_shrinking_the_type() {
        let font = make_vector_test_font();
        let mut list = MessageList::new(3, 0, 6, 2000);
        for line in ["北线接应", "首波来敌", "坚守西门"] {
            post(&mut list, line, true);
        }
        let view = [0, 0, 1752, 1080];
        let (_, full) = render(&font, &list, view, [0.; 2]);
        let (mut fill, mut text) = (vec![], vec![]);
        let mut panel = Panel {
            font: &font,
            strings: &Strings::new(None),
            cam: [0.; 2],
            fill: &mut fill,
            text: &mut text,
        };
        let bounds = panel.dispatches(view, list.messages(), 90).unwrap();
        assert!(bounds[1] + bounds[3] <= 90);
        assert!(text.len() < full.len());
        // Compare the same glyphs: the shortened block keeps the newest rows.
        assert!(!text.is_empty());
        for (actual, expected) in text.iter().zip(&full[full.len() - text.len()..]) {
            assert_eq!(actual.uv_origin, expected.uv_origin);
            assert_eq!(actual.size, expected.size);
        }
    }

    #[test]
    fn white_dispatches_wrap_at_tracker_body_size_without_losing_hanzi() {
        let font = make_vector_test_font();
        let mut list = MessageList::new(3, 0, 6, 2000);
        let line = "你指挥国民革命军第29军，守住卢沟桥至宛平城西门的通道。";
        post(&mut list, line, true);
        post(&mut list, "北线接应", true);
        let cam = [-1254., 5365.];
        for view in [
            [0, 0, 472, 448],
            [10, 32, 632, 568],
            [0, 0, 1368, 1120],
            [0, 0, 1920, 1050],
        ] {
            let [left, top, width, _] =
                crate::app::presentation::mission_layout::tracker_bounds(view, true);
            let (boxes, glyphs) = render(&font, &list, view, cam);
            assert_eq!(boxes.len(), 1);
            let bg = &boxes[0];
            assert_eq!(bg.tint, rgb(DARK));
            assert_eq!(bg.position[1] - cam[1], top as f32);
            assert!(bg.position[0] + bg.size[0] < cam[0] + left as f32);
            assert!(bg.position[1] + bg.size[1] < cam[1] + (view[1] + view[3]) as f32);
            let height = (width * 25 / 390) as f32;
            let sample = font.build_text(
                "你",
                0.,
                0.,
                height / font.cell_height(),
                0.,
                rgb(WHITE),
                cam,
            );
            assert_eq!(glyphs[0].size, sample[0].size);
            assert_eq!(glyphs.len(), line.chars().count() + 4);
            // The typewriter path packs the text colour as RGB565.
            assert!(glyphs.iter().all(|g| g.tint == rgb([240, 244, 232])));
            for g in &glyphs {
                for axis in 0..2 {
                    assert!(g.position[axis] >= bg.position[axis] - 1.0);
                    assert!(
                        g.position[axis] + g.size[axis] <= bg.position[axis] + bg.size[axis] + 1.0
                    );
                }
            }
            if view[2] == 472 {
                assert!(
                    glyphs[line.chars().count() - 1].position[1] > glyphs[0].position[1] + height
                );
            }
        }
    }

    #[test]
    fn tiny_views_and_bursts_stay_bounded() {
        let font = make_vector_test_font();
        let mut list = MessageList::new(3, 0, 6, 2000);
        for _ in 0..6 {
            post(
                &mut list,
                "铁路桥东端请求接应，守住卢沟桥至宛平城西门的通道。",
                true,
            );
        }
        let empty = render(&font, &list, [0, 0, 0, 0], [0.; 2]);
        assert!(empty.0.is_empty() && empty.1.is_empty());
        let (boxes, glyphs) = render(&font, &list, [0, 0, 472, 140], [0.; 2]);
        assert!(!glyphs.is_empty());
        assert!(boxes[0].position[1] + boxes[0].size[1] <= 140.);
    }

    #[test]
    fn wrapped_dispatch_reveals_once_across_lines_and_expires() {
        let font = make_vector_test_font();
        let mut list = MessageList::new(3, 0, 6, 2000);
        let view = [0, 0, 472, 448];
        let draw = |list: &MessageList| render(&font, list, view, [0.; 2]);
        assert!(draw(&list).0.is_empty());
        let text = "北线接应 派步兵到铁路桥东端接应守军守住卢沟桥至宛平城西门的通道。";
        post(&mut list, text, false);
        for (i, _) in text.char_indices().enumerate() {
            list.advance_reveal(10 + 16 * i as u32);
            let visible = text.chars().take(i + 1).filter(|c| *c != ' ').count();
            assert_eq!(draw(&list).1.len(), visible, "step {i}");
        }
        list.manage(1001);
        assert!(draw(&list).0.is_empty());
    }
}
