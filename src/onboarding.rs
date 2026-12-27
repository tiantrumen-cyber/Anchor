//! First-run walkthrough. It never creates tasks or sends data.
use crate::Anchor;
use eframe::egui::*;

const INK: Color32 = Color32::from_rgb(23, 43, 51);
const MUTED: Color32 = Color32::from_rgb(81, 99, 107);
const TEAL: Color32 = Color32::from_rgb(8, 119, 111);
const LINE: Color32 = Color32::from_rgb(217, 226, 228);
const MINT: Color32 = Color32::from_rgb(228, 244, 240);
const WHITE: Color32 = Color32::WHITE;
const SUN: Color32 = Color32::from_rgb(242, 170, 108);

struct Page {
    title: &'static str,
    lines: [&'static str; 3],
}
const PAGES: [Page; 3] = [
    Page {
        title: "从今天最重要的事开始",
        lines: [
            "新建一个任务，写下今天想完成的目标。",
            "有了几项安排后，可以和 AI 调整计划，",
            "一起选出最值得先做的事。",
        ],
    },
    Page {
        title: "专注做好下一步",
        lines: [
            "把目标拆成可以逐项确认的完成条件。",
            "进入专注后，每勾选一项，进度就会更新。",
            "暂时不做的事，可以留到下一轮。",
        ],
    },
    Page {
        title: "由你确认每一项成果",
        lines: [
            "在「AI 动态」里查看收到的阶段汇报。",
            "核对结果，确认后再记入工作进展。",
            "收工时，回顾今天完成的事。",
        ],
    },
];

fn label(p: &Painter, at: Pos2, text: &str, size: f32, color: Color32, bold: bool) {
    let font = if bold {
        FontId::new(size, FontFamily::Name("Bold".into()))
    } else {
        FontId::proportional(size)
    };
    p.text(at, Align2::LEFT_CENTER, text, font, color);
}

fn button(ui: &mut Ui, at: Pos2, width: f32, caption: &str, primary: bool) -> bool {
    let r = Rect::from_center_size(at, vec2(width, 48.));
    let response = ui
        .interact(r, ui.id().with(caption), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, caption));
    let p = ui.painter();
    let hot = response.hovered() || response.has_focus();
    let bg = match (primary, hot, response.is_pointer_button_down_on()) {
        (true, _, true) => Color32::from_rgb(5, 77, 73),
        (true, true, _) => Color32::from_rgb(6, 98, 92),
        (true, _, _) => TEAL,
        (false, _, true) => LINE,
        (false, true, _) => MINT,
        _ => WHITE,
    };
    p.rect_filled(r, 10, bg);
    if response.has_focus() {
        p.rect_stroke(
            r.expand(2.),
            11,
            Stroke::new(2_f32, TEAL),
            StrokeKind::Outside,
        );
    }
    p.text(
        at,
        Align2::CENTER_CENTER,
        caption,
        FontId::proportional(16.),
        if primary { WHITE } else { MUTED },
    );
    response.clicked()
}

// A paper checklist floats above tide lines. Marks on it change with each page.
fn illustration(p: &Painter, c: Pos2, step: usize) {
    let at = |x: f32, y: f32| c + vec2(x, y);
    let box_at = |x, y, w, h| Rect::from_min_size(at(x, y), vec2(w, h));
    p.circle_filled(c, 209., MINT);
    p.circle_filled(at(114., -134.), 47., SUN);
    for (x, y) in [(-163., -95.), (-134., -116.), (-120., -88.)] {
        p.add(Shape::line(
            vec![
                at(x - 9., y - 3.),
                at(x - 4., y - 2.),
                at(x, y + 2.),
                at(x + 4., y - 2.),
                at(x + 9., y - 3.),
            ],
            Stroke::new(2_f32, TEAL),
        ));
    }
    for (i, col) in [
        Color32::from_rgb(166, 219, 207),
        Color32::from_rgb(101, 184, 174),
        TEAL,
    ]
    .into_iter()
    .enumerate()
    {
        let wave = (0..=100)
            .map(|n| {
                let x = n as f32 * 4.6 - 230.;
                at(x, 74. + 26. * i as f32 + (x * 0.032 + i as f32).sin() * 8.)
            })
            .collect();
        p.add(Shape::line(wave, Stroke::new(2_f32, col)));
    }
    p.rect_filled(
        box_at(-95., -125., 230., 288.),
        17,
        Color32::from_rgb(181, 222, 212),
    );
    let page = box_at(-110., -141., 230., 288.);
    p.rect_filled(page, 17, WHITE);
    p.rect_stroke(page, 17, Stroke::new(2_f32, TEAL), StrokeKind::Inside);
    p.rect_filled(box_at(-43., -149., 96., 20.), 7, TEAL);
    p.rect_filled(box_at(-78., -97., 102., 11.), 5, INK);
    p.rect_filled(box_at(-78., -71., 159., 5.), 2, LINE);
    for i in 0..3 {
        let y = -25. + i as f32 * 51.;
        let checked = i < step;
        let marker = at(-65., y);
        p.circle_stroke(
            marker,
            11.,
            Stroke::new(2_f32, if checked { TEAL } else { MUTED }),
        );
        if checked {
            p.circle_filled(marker, 11., TEAL);
            p.add(Shape::line(
                vec![at(-71., y), at(-67., y + 4.), at(-59., y - 5.)],
                Stroke::new(2_f32, WHITE),
            ));
        }
        p.rect_filled(
            box_at(-37., y - 5., [115., 91., 105.][i], 9.),
            4,
            if checked { TEAL } else { LINE },
        );
    }
    let badge = at(118., 85.);
    p.circle_filled(badge, 49., WHITE);
    p.circle_filled(badge, 43., TEAL);
    match step {
        0 => {
            p.line_segment(
                [badge - vec2(17., 0.), badge + vec2(17., 0.)],
                Stroke::new(4_f32, WHITE),
            );
            p.line_segment(
                [badge - vec2(0., 17.), badge + vec2(0., 17.)],
                Stroke::new(4_f32, WHITE),
            );
        }
        1 => {
            p.circle_stroke(badge, 20., Stroke::new(3_f32, WHITE));
            p.circle_stroke(badge, 10., Stroke::new(3_f32, WHITE));
            p.circle_filled(badge, 3., WHITE);
        }
        _ => {
            p.add(Shape::line(
                vec![at(98., 84.), at(112., 98.), at(138., 71.)],
                Stroke::new(5_f32, WHITE),
            ));
        }
    }
}

#[derive(PartialEq, Debug)]
enum Navigation {
    Back,
    Next,
    Close,
}
fn draw(ctx: &Context, step: usize) -> Option<Navigation> {
    let mut nav = None;
    CentralPanel::default()
        .frame(Frame::NONE.fill(WHITE))
        .show(ctx, |ui| {
            let center = ui.max_rect().center();
            let at = |x: f32, y: f32| center + vec2(x, y);
            let p = ui.painter().clone();
            let page = &PAGES[step];
            let left = -476.;
            let brand = at(left + 18., -310.);
            p.rect_filled(Rect::from_center_size(brand, vec2(36., 36.)), 10, TEAL);
            p.circle_stroke(brand - vec2(0., 7.), 3., Stroke::new(2_f32, WHITE));
            p.line_segment(
                [brand - vec2(0., 4.), brand + vec2(0., 10.)],
                Stroke::new(2_f32, WHITE),
            );
            p.line_segment(
                [brand - vec2(6., 2.), brand + vec2(6., -2.)],
                Stroke::new(2_f32, WHITE),
            );
            p.add(Shape::line(
                vec![
                    brand + vec2(-10., 2.),
                    brand + vec2(-7., 7.),
                    brand + vec2(0., 10.),
                    brand + vec2(7., 7.),
                    brand + vec2(10., 2.),
                ],
                Stroke::new(2_f32, WHITE),
            ));
            label(&p, at(left + 49., -310.), "Anchor", 23., INK, true);
            if button(ui, at(438., -310.), 100., "跳过引导", false) {
                nav = Some(Navigation::Close)
            }
            illustration(&p, at(258., -4.), step);
            label(
                &p,
                at(left, -161.),
                &format!("使用指南    {} / {}", step + 1, PAGES.len()),
                15.,
                TEAL,
                true,
            );
            label(&p, at(left, -97.), page.title, 34., INK, true);
            for (i, line) in page.lines.iter().enumerate() {
                label(&p, at(left, -23. + 35. * i as f32), line, 17., MUTED, false);
            }
            for i in 0..PAGES.len() {
                p.rect_filled(
                    Rect::from_min_size(at(left + i as f32 * 45., 109.), vec2(36., 5.)),
                    3,
                    if i <= step { TEAL } else { LINE },
                );
            }
            if step > 0 && button(ui, at(-422., 186.), 108., "上一步", false) {
                nav = Some(Navigation::Back);
            }
            let last = step + 1 == PAGES.len();
            if button(
                ui,
                at(-141., 186.),
                160.,
                if last { "开始使用" } else { "下一步" },
                true,
            ) {
                nav = Some(if last {
                    Navigation::Close
                } else {
                    Navigation::Next
                });
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                nav = Some(Navigation::Close);
            }
        });
    nav
}
impl Anchor {
    pub(crate) fn guide_ui(&mut self, ctx: &Context) {
        let Some(index) = self.guide else {
            return;
        };
        let step = index.min(PAGES.len() - 1);
        match draw(ctx, step) {
            Some(Navigation::Close) => self.finish_guide(),
            Some(Navigation::Next) => self.guide = Some(step + 1),
            Some(Navigation::Back) => self.guide = Some(step.saturating_sub(1)),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guide_navigation() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Bold".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        for size in [vec2(1240., 848.), vec2(1540., 900.)] {
            for step in 0..3 {
                let frame = |events| {
                    let mut nav = None;
                    let _ = ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                            events,
                            ..Default::default()
                        },
                        |ctx| nav = draw(ctx, step),
                    );
                    nav
                };
                let click = |dx, dy| {
                    let pos = (size * 0.5).to_pos2() + vec2(dx, dy);
                    let event = |pressed| Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    };
                    frame(vec![Event::PointerMoved(pos)]);
                    frame(vec![event(true)]);
                    frame(vec![event(false)])
                };
                frame(vec![]);
                assert_eq!(click(438., -310.), Some(Navigation::Close));
                assert_eq!(click(-422., 186.), (step > 0).then_some(Navigation::Back));
                assert_eq!(
                    click(-141., 186.),
                    Some(if step == 2 {
                        Navigation::Close
                    } else {
                        Navigation::Next
                    })
                );
            }
        }
    }
}
