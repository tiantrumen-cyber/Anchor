//! Home is an action source. The application owns selection, ordering and persistence.
use crate::{
    Action,
    model::{Board, Task},
    opportunities::{Candidate, Discovery},
};
use eframe::egui::*;
use std::collections::HashMap;

use crate::theme::{BLUE, CANVAS, INK, LINE, MUTED, PALE, PRIMARY, RUST, TEAL, TINT, WHITE};
const ROW: f32 = 72.;
const TOP: f32 = 394.;

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn font(size: f32, strong: bool) -> FontId {
    if strong {
        FontId::new(size, FontFamily::Name("Bold".into()))
    } else {
        FontId::proportional(size)
    }
}
fn label(p: &Painter, r: Rect, text: &str, size: f32, c: Color32, strong: bool) {
    if text.is_empty() {
        return;
    }
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(
        text.replace(['\n', '\r'], " "),
        font(size, strong),
        c,
    );
    job.wrap.max_width = r.width().max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let g = p.layout_job(job);
    p.galley(pos2(r.left(), r.center().y - g.size().y / 2.), g, c);
}
fn line(p: &Painter, origin: Pos2, points: &[(f32, f32)], color: Color32) {
    p.add(Shape::line(
        points.iter().map(|&(x, y)| origin + vec2(x, y)).collect(),
        Stroke::new(1.7_f32, color),
    ));
}
fn interact(ui: &mut Ui, r: Rect, id: impl std::hash::Hash, name: &str, sense: Sense) -> Response {
    let resp = ui
        .interact(r, ui.id().with(id), sense)
        .on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    if resp.hovered() || resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(
            r,
            16,
            Color32::from_rgba_unmultiplied(
                3,
                88,
                135,
                if resp.is_pointer_button_down_on() {
                    35
                } else {
                    17
                },
            ),
        );
    }
    if resp.has_focus() {
        ui.painter()
            .rect_stroke(r, 20, Stroke::new(1.7_f32, TEAL), StrokeKind::Inside);
        if resp.gained_focus() && !ui.clip_rect().contains_rect(r) {
            resp.scroll_to_me(Some(Align::Center));
        }
    }
    resp
}
fn outlined(ui: &Ui, r: Rect, fill: Color32) {
    ui.painter().rect_stroke(
        r,
        22,
        Stroke::new(1_f32, crate::theme::button_edge(fill)),
        StrokeKind::Inside,
    );
}
fn button(ui: &mut Ui, r: Rect, title: &str, bg: Color32, c: Color32) -> bool {
    let p = ui.painter();
    p.rect_filled(r, 22, bg);
    if bg != PRIMARY && bg != INK {
        outlined(ui, r, bg);
    }
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        title,
        font(15., bg != WHITE),
        c,
    );
    interact(ui, r, title, title, Sense::click()).clicked()
}
fn header(ui: &mut Ui, x: f32, end: f32, y: f32, out: &mut Option<Action>) {
    let p = ui.painter().clone();
    p.rect_filled(rect(x - 10., y + 24., end - x + 20., 56.), 28, WHITE);
    p.rect_filled(rect(x - 3., y + 29., 156., 46.), 23, INK);
    let brand = pos2(x + 18., y + 52.);
    p.rect_filled(rect(x, y + 34., 36., 36.), 18, INK);
    p.circle_stroke(brand - vec2(0., 7.), 3., Stroke::new(2_f32, WHITE));
    line(&p, brand, &[(0., -4.), (0., 10.)], WHITE);
    line(&p, brand, &[(-6., -2.), (6., -2.)], WHITE);
    line(
        &p,
        brand,
        &[
            (-10., 2.),
            (-8., 6.),
            (-4., 9.),
            (0., 10.),
            (4., 9.),
            (8., 6.),
            (10., 2.),
        ],
        WHITE,
    );
    label(
        &p,
        rect(x + 49., y + 30., 98., 44.),
        "Anchor",
        23.,
        WHITE,
        true,
    );
    // Lay out from the right edge with identical 8-point gutters.
    let mut left = end - (116. + 104. + 86. + 84. + 3. * 8.);
    for (w, title, action) in [
        (116., "调整安排", Action::Discuss),
        (104., "AI 动态", Action::Activity),
        (86., "收工", Action::FinishDay),
        (84., "设置", Action::Settings),
    ] {
        let r = rect(left, y + 30., w, 44.);
        left = r.right() + 8.;
        let o = pos2(r.left() + 21., y + 52.);
        if title == "调整安排" {
            for (dy, sx) in [(-5., -2.), (5., 3.)] {
                line(&p, o, &[(-8., dy), (8., dy)], MUTED);
                p.circle_filled(o + vec2(sx, dy), 3., MUTED);
            }
        } else if title == "AI 动态" {
            line(
                &p,
                o,
                &[
                    (-9., 1.),
                    (-5., 1.),
                    (-2., -6.),
                    (2., 7.),
                    (5., 0.),
                    (9., 0.),
                ],
                MUTED,
            );
        } else if title == "收工" {
            p.circle_stroke(o, 8., Stroke::new(1.6_f32, MUTED));
            line(&p, o, &[(0., -4.), (0., 0.), (4., 2.)], MUTED);
        } else {
            p.circle_stroke(o, 6.7, Stroke::new(1.7_f32, MUTED));
            p.circle_stroke(o, 2.5, Stroke::new(1.5_f32, MUTED));
            for k in 0..8 {
                let dir = Vec2::angled(k as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([o + dir * 6.7, o + dir * 9.2], Stroke::new(2.3_f32, MUTED));
            }
        }
        label(
            &p,
            rect(r.left() + 38., r.top(), r.width() - 40., r.height()),
            title,
            15.,
            INK,
            false,
        );
        if interact(ui, r, ("nav", title), title, Sense::click()).clicked() {
            *out = Some(action);
        }
    }
}
fn suggestion(ui: &mut Ui, x: f32, end: f32, y: f32, advice: &str, board: &Board) -> f32 {
    use chrono::Datelike;
    let p = ui.painter().clone();
    let empty = board.tasks.iter().all(|t| t.done);
    let text = if advice.trim().is_empty() {
        if empty {
            "粘贴收到的原话，或写下想推进的事。"
        } else {
            "选择一项工作，查看接下来要完成的步骤。"
        }
    } else {
        advice
    };
    let galley = p.layout(
        text.to_owned(),
        font(15., false),
        WHITE,
        (end - x - 44.).max(120.),
    );
    let height = (58. + galley.size().y + 18.).max(96.);
    crate::theme::atmos(&p, rect(x, y + 104., end - x, height));
    let day = chrono::Local::now().date_naive();
    let weekday =
        ["一", "二", "三", "四", "五", "六", "日"][day.weekday().num_days_from_monday() as usize];
    label(
        &p,
        rect(x + 22., y + 111., end - x - 250., 40.),
        if empty {
            "今天想做什么？"
        } else {
            "今日建议"
        },
        25.,
        WHITE,
        false,
    );
    p.text(
        pos2(end - 22., y + 127.),
        Align2::RIGHT_CENTER,
        format!("{} 月 {} 日   星期{}", day.month(), day.day(), weekday),
        font(15., false),
        WHITE,
    );
    let mut text_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(rect(
                x + 22.,
                y + 162.,
                (end - x - 44.).max(120.),
                galley.size().y,
            ))
            .id_salt("home-advice-text"),
    );
    text_ui.set_clip_rect(ui.clip_rect());
    text_ui.add(
        Label::new(RichText::new(text).size(15.).color(WHITE))
            .wrap()
            .selectable(true),
    );
    height - 96.
}

/// Keep every row anchored to a work id and an original (unfiltered) step index.
fn handoffs(
    ui: &mut Ui,
    x: f32,
    end: f32,
    offset: f32,
    items: &[&Task],
    offers: &[Candidate],
    scan: &Discovery,
    configured: bool,
    out: &mut Option<Action>,
) -> f32 {
    if items.is_empty() {
        return 0.;
    }
    let count = offers.len();
    let start = 212. + offset;
    let width = end - x;
    let p = ui.painter().clone();
    let collapsed_id = ui.id().with("handoffs-compact");
    let page_id = ui.id().with("handoffs-page");
    let compact = ui.data(|d| d.get_temp::<bool>(collapsed_id).unwrap_or(true));
    let pages = count.div_ceil(3).max(1);
    let page = ui
        .data(|d| d.get_temp::<usize>(page_id).unwrap_or_default())
        .min(pages - 1);
    let visible = if compact {
        0
    } else {
        (count - page * 3).min(3)
    };
    let height = 46. + visible as f32 * 46.;
    let panel = rect(x, start, width, height);
    p.rect_filled(panel, 24, WHITE);
    let head = rect(x + 10., start + 6., 168., 34.);
    if count > 0 {
        outlined(ui, head, WHITE);
        let chevron = if compact {
            &[(-3., -5.), (2., 0.), (-3., 5.)]
        } else {
            &[(-5., -3.), (0., 2.), (5., -3.)]
        };
        line(&p, pos2(x + 25., start + 23.), chevron, TEAL);
        label(
            &p,
            rect(x + 42., start, 160., 46.),
            &format!("可先交给 AI    {count}"),
            16.,
            TEAL,
            true,
        );
        if interact(
            ui,
            head,
            "collapse-offers",
            "展开或收起 AI 建议",
            Sense::click(),
        )
        .clicked()
        {
            ui.data_mut(|d| d.insert_temp(collapsed_id, !compact));
        }
    } else {
        label(
            &p,
            rect(x + 16., start, 290., 46.),
            "暂无可直接交给 AI 的步骤",
            15.,
            MUTED,
            false,
        );
    }
    let mut right = end - 12.;
    if configured {
        right -= 130.;
        if scan.busy() {
            label(
                &p,
                rect(right + 8., start, 120., 46.),
                "正在分析…",
                15.,
                TEAL,
                true,
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
        } else if button(
            ui,
            rect(right, start + 6., 130., 34.),
            "让 AI 再分析",
            WHITE,
            TEAL,
        ) {
            *out = Some(Action::Scan);
        }
    }
    if !configured && count == 0 {
        right -= 120.;
        if button(
            ui,
            rect(right, start + 6., 120., 34.),
            "连接模型",
            WHITE,
            TEAL,
        ) {
            *out = Some(Action::Connect);
        }
    }
    if pages > 1 && !compact {
        right -= 132.;
        if button(
            ui,
            rect(right, start + 6., 120., 34.),
            &format!("换一组   {} / {pages}", page + 1),
            TINT,
            TEAL,
        ) {
            ui.data_mut(|d| d.insert_temp(page_id, (page + 1) % pages));
        }
    }
    let hint = if items
        .iter()
        .filter(|t| t.execution.step().is_some())
        .count()
        >= 4
    {
        "已有 4 项或更多工作在跟进，建议先收尾"
    } else if !scan.message.is_empty() {
        scan.message.as_str()
    } else if configured {
        "分析时会发送工作摘要和未完成步骤"
    } else if count > 0 {
        "按工作顺序推荐，点击查看交付要求"
    } else {
        "可以在工作页标记步骤，或连接模型进一步分析"
    };
    let left = x + if count > 0 { 200. } else { 246. };
    label(
        &p,
        rect(left, start, right - left - 10., 46.),
        hint,
        14.,
        MUTED,
        false,
    );
    let detail_id = ui.id().with("candidate-detail");
    let shown = ui.data(|d| d.get_temp::<(u64, Option<usize>)>(detail_id));
    let mut extra = 0.;
    for (n, c) in offers.iter().skip(page * 3).take(visible).enumerate() {
        let Some(task) = items.iter().find(|t| t.id == c.task) else {
            continue;
        };
        let pending = c.pending_run.is_some();
        let y = start + 46. + n as f32 * 46. + extra;
        let id = (c.task, c.step);
        let open = shown == Some(id);
        let button_x = end - 135.;
        let w = button_x - x - 36.;
        let name = rect(x + 18., y, w * 0.31, 46.);
        let task_label = &task.title;
        p.hline((x + 15.)..=(end - 15.), y, (1., LINE));
        label(&p, name, task_label, 15., INK, true);
        let step_x = name.right() + 6.;
        label(
            &p,
            rect(step_x, y, w * 0.37, 46.),
            if !pending && c.action == task.title {
                "先准备可核对的初稿"
            } else {
                &c.action
            },
            15.,
            INK,
            false,
        );
        let deliver_x = step_x + w * 0.37 + 10.;
        label(
            &p,
            rect(deliver_x, y, button_x - deliver_x - 5., 46.),
            &if pending {
                c.outcome.clone()
            } else {
                format!("→  {}", c.outcome)
            },
            15.,
            if pending { BLUE } else { MUTED },
            false,
        );
        if interact(
            ui,
            rect(x + 8., y + 3., button_x - x - 16., 40.),
            ("candidate", id),
            &format!("查看交付要求 {}", c.action),
            Sense::click(),
        )
        .clicked()
        {
            ui.data_mut(|d| {
                if open {
                    d.remove::<(u64, Option<usize>)>(detail_id)
                } else {
                    d.insert_temp(detail_id, id)
                }
            });
        }
        let legacy = pending && task.execution.pending_prompt().is_none();
        let copy = if legacy {
            "查看工作"
        } else if pending {
            "重新复制"
        } else if c.step.is_none() {
            "添加并复制"
        } else {
            "复制指令"
        };
        let r = rect(button_x, y + 5., 121., 36.);
        p.rect_filled(r, 18, WHITE);
        outlined(ui, r, WHITE);
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            copy,
            font(15., true),
            INK,
        );
        if interact(ui, r, ("handoff", id), copy, Sense::click()).clicked() {
            *out = Some(if legacy {
                Action::Expand(c.task)
            } else {
                Action::Handoff(c.task, c.step)
            });
        }
        if open {
            extra = 70.;
            p.rect_filled(
                rect(x, y + 46., width, height + extra - (y - start) - 46.),
                10,
                PALE,
            );
            let area = rect(x + 18., y + 46., w - 4., 64.);
            let mut child = ui.new_child(UiBuilder::new().max_rect(area).id_salt(("detail", id)));
            child.set_clip_rect(area);
            ScrollArea::vertical().show(&mut child, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{}\n{}",
                        if pending {
                            format!("第 {} 步 · {}", c.step.unwrap_or(0) + 1, c.action)
                        } else if c.action.chars().count() > 18
                            || c.outcome.chars().count() > 13
                            || task.title.chars().count() > 16
                        {
                            format!("{} · {} → {}", task.title, c.action, c.outcome)
                        } else if c.step.is_none() {
                            "确认后会把这一步添加到工作中，并将指令复制到剪贴板。".to_string()
                        } else {
                            format!(
                                "第 {} 步 · {}",
                                c.step.unwrap_or(0) + 1,
                                if c.inferred {
                                    "建议先核对输入材料"
                                } else {
                                    "已标记可交给 AI"
                                }
                            )
                        },
                        c.basis
                    ))
                    .size(14.)
                    .color(MUTED),
                );
            });
            if !legacy
                && button(
                    ui,
                    rect(button_x, y + 56., 121., 36.),
                    "查看工作",
                    WHITE,
                    TEAL,
                )
            {
                *out = Some(Action::Expand(c.task));
            }
        }
    }
    height + extra - 14.
}
fn capture(
    ui: &mut Ui,
    input: &mut String,
    shift: f32,
    x: f32,
    end: f32,
    highlight: bool,
    out: &mut Option<Action>,
) {
    let p = ui.painter().clone();
    let id = ui.id().with("capture");
    let r = rect(x, shift + 243., end - x, 62.);
    let active = ui.memory(|m| m.has_focus(id)) || highlight;
    if active {
        p.rect_filled(r.expand(3.), 14, TINT);
    }
    p.rect_filled(r, 24, WHITE);
    p.rect_stroke(
        r,
        24,
        Stroke::new(
            if active { 1.7_f32 } else { 1.2_f32 },
            if active { TEAL } else { LINE },
        ),
        StrokeKind::Inside,
    );
    let plus = pos2(x + 29., shift + 274.);
    line(&p, plus, &[(-8., 0.), (8., 0.)], TEAL);
    line(&p, plus, &[(0., -8.), (0., 8.)], TEAL);
    let res = ui.put(
        rect(x + 54., shift + 257., end - x - 305., 34.),
        TextEdit::singleline(input)
            .id(id)
            .frame(false)
            .font(FontId::proportional(17.))
            .desired_width(f32::INFINITY)
            .hint_text(
                RichText::new("例如，周五前整理测试结果，给出初步结论").color(crate::theme::HINT),
            ),
    );
    if button(
        ui,
        rect(end - 234., shift + 252., 116., 44.),
        "快速记录",
        TINT,
        TEAL,
    ) {
        *out = Some(Action::Capture);
    }
    let submit = button(
        ui,
        rect(end - 110., shift + 252., 100., 44.),
        "添加工作",
        PRIMARY,
        WHITE,
    );
    if submit || (res.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
        *out = Some(Action::Prepare);
        res.request_focus();
    }
}

fn guide_row(
    ui: &mut Ui,
    shift: f32,
    x: f32,
    end: f32,
    empty: bool,
    preview: bool,
    out: &mut Option<Action>,
) {
    let hint = if empty {
        "第一步    输入后按 Enter，或点击「添加工作」。"
    } else if preview {
        "勾选已完成的步骤，或点右侧「展开」讨论这项工作。"
    } else {
        "点击工作查看步骤。拖动左侧手柄可以调整顺序。"
    };
    ui.painter()
        .rect_filled(rect(x, shift + 313., end - x - 106., 40.), 20, TINT);
    label(
        ui.painter(),
        rect(x + 16., shift + 314., end - x - 128., 38.),
        hint,
        15.,
        TEAL,
        false,
    );
    if button(
        ui,
        rect(end - 92., shift + 313., 92., 40.),
        "跳过引导",
        WHITE,
        MUTED,
    ) {
        *out = Some(Action::Skip);
    }
}
fn preview(ui: &mut Ui, shift: f32, task: &Task, end: f32, bottom: f32, out: &mut Option<Action>) {
    let p = ui.painter().clone();
    let x = end - 352.;
    p.vline(x - 18., (shift + 350.0)..=bottom, (1., LINE));
    let done = task.steps.iter().filter(|s| s.done).count();
    label(
        &p,
        rect(x + 10., shift + 345., 159., 44.),
        &format!("步骤   {done} / {}", task.steps.len()),
        17.,
        INK,
        true,
    );
    if button(
        ui,
        rect(end - 148., shift + 345., 96., 44.),
        "展开",
        TINT,
        TEAL,
    ) {
        *out = Some(Action::Expand(task.id));
    }
    let close = rect(end - 44., shift + 345., 44., 44.);
    outlined(ui, close, WHITE);
    line(&p, close.center(), &[(-6., -6.), (6., 6.)], MUTED);
    line(&p, close.center(), &[(6., -6.), (-6., 6.)], MUTED);
    if interact(ui, close, "collapse", "收起步骤", Sense::click()).clicked() {
        *out = Some(Action::Select(task.id));
    }
    if task.steps.is_empty() {
        label(
            &p,
            rect(x + 10., (TOP + shift) + 12., 338., 48.),
            "还没有步骤，展开工作后可以补充。",
            15.,
            MUTED,
            false,
        );
        return;
    }
    let area = rect(x, TOP + shift, end - x, bottom - (TOP + shift));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(area)
            .id_salt(("preview", task.id)),
    );
    child.set_clip_rect(area);
    child.spacing_mut().item_spacing.y = 0.;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(&mut child, ROW, task.steps.len(), |ui, range| {
            for i in range {
                let s = &task.steps[i];
                let (r, _) = ui.allocate_exact_size(vec2(area.width() - 12., ROW), Sense::hover());
                let p = ui.painter();
                let dot = pos2(x + 34., r.center().y);
                if s.done {
                    p.circle_filled(dot, 11., TEAL);
                    line(p, dot, &[(-6., 0.), (-2., 4.), (6., -5.)], WHITE);
                } else {
                    p.circle_stroke(dot, 10., Stroke::new(1.5_f32, MUTED));
                }
                let status = if s.done {
                    "已完成"
                } else if task.execution.step() == Some(i) {
                    task.execution.status()
                } else if crate::opportunities::local(task, Some(i)).is_some() {
                    "可交给 AI"
                } else {
                    "待完成"
                };
                label(
                    p,
                    rect(x + 58., r.top() + 10., 272., 26.),
                    &s.text,
                    16.,
                    INK,
                    false,
                );
                label(
                    p,
                    rect(x + 58., r.top() + 36., 272., 23.),
                    status,
                    14.,
                    if s.done || status == "可交给 AI" {
                        TEAL
                    } else {
                        MUTED
                    },
                    false,
                );
                p.hline(x..=r.right(), r.bottom() - 1., (1., LINE));
                if interact(ui, r.shrink2(vec2(0., 2.)), i, &s.text, Sense::click()).clicked() {
                    *out = Some(Action::Toggle(task.id, i));
                }
            }
        });
}

fn row_text(p: &Painter, r: Rect, t: &Task, status: &str) {
    let title_x = r.left() + 52.;
    let cy = r.center().y;
    let progress_x = r.right() - 214.;
    let size = progress_x - title_x - 14.;
    let next = if t.next.trim().is_empty() {
        t.steps
            .iter()
            .find(|s| !s.done)
            .map_or("", |s| s.text.as_str())
    } else {
        &t.next
    };
    let single = next.trim().is_empty() || next == t.title;
    label(
        p,
        rect(title_x, cy - if single { 14. } else { 26. }, size, 28.),
        &t.title,
        17.,
        INK,
        true,
    );
    if !single {
        label(
            p,
            rect(title_x, cy + 1., size, 24.),
            next,
            14.,
            MUTED,
            false,
        );
    }
    if !t.steps.is_empty() {
        let done = t.steps.iter().filter(|s| s.done).count();
        label(
            p,
            rect(progress_x, cy - 17., 76., 22.),
            &format!("{done} / {} 步", t.steps.len()),
            13.,
            MUTED,
            false,
        );
        p.rect_filled(rect(progress_x, cy + 10., 66., 4.), 2, LINE);
        if done > 0 {
            p.rect_filled(
                rect(
                    progress_x,
                    cy + 10.,
                    66. * done as f32 / t.steps.len() as f32,
                    4.,
                ),
                2,
                TEAL,
            );
        }
    }
    let tone = if status.contains("阻塞") || status.contains("失败") || status.contains("异常")
    {
        RUST
    } else if status == "可交给 AI" || status == "待我确认" {
        TEAL
    } else if status.contains("等待")
        || status.contains("执行")
        || status.ends_with("中")
        || status.contains("接入")
    {
        BLUE
    } else {
        MUTED
    };
    if !status.is_empty() {
        let dot = pos2(progress_x + 83., cy);
        if tone == RUST {
            p.circle_stroke(dot, 6., Stroke::new(1.5_f32, tone));
            line(p, dot, &[(-3., 0.), (3., 0.)], tone);
        } else if tone == BLUE {
            p.circle_stroke(dot, 5.5, Stroke::new(1.5_f32, tone));
            line(p, dot, &[(0., -3.), (0., 0.), (2.5, 1.5)], tone);
        } else if tone == TEAL {
            p.circle_filled(dot, 4., tone);
        } else {
            p.circle_stroke(dot, 4., Stroke::new(1.5_f32, tone));
        }
    }
    label(
        p,
        rect(progress_x + 94., cy - 14., 108., 28.),
        status,
        14.,
        tone,
        tone == TEAL || tone == RUST,
    );
}

// Pointer drag and keyboard movement both address stable work ids. The destination
// is the old index of the target, even when moving down the list.
fn work_list(
    ui: &mut Ui,
    items: &[&Task],
    selected: Option<u64>,
    status: &HashMap<u64, String>,
    area: Rect,
    out: &mut Option<Action>,
) {
    let mut child = ui.new_child(UiBuilder::new().max_rect(area).id_salt("works"));
    child.set_clip_rect(area);
    child.spacing_mut().item_spacing.y = 0.;
    let drag_id = child.id().with("moving");
    let mut moving = child.data(|d| d.get_temp::<u64>(drag_id));
    let released = child.input(|i| i.pointer.any_released());
    let pos = child.input(|i| i.pointer.interact_pos());
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .drag_to_scroll(false)
        .show_rows(&mut child, ROW, items.len(), |ui, range| {
            for i in range {
                let task = items[i];
                let id = task.id;
                let (r, _) = ui.allocate_exact_size(vec2(area.width() - 12., ROW), Sense::hover());
                let p = ui.painter().clone();
                let cy = r.center().y;
                let x = r.left();
                let active = selected == Some(id);
                p.rect_filled(
                    r.shrink2(vec2(0., 3.)),
                    14,
                    if active || moving == Some(id) {
                        TINT
                    } else {
                        WHITE
                    },
                );
                let grip = rect(x, cy - 25., 44., 50.);
                for dx in [19., 25.] {
                    for dy in [-6., 0., 6.] {
                        p.circle_filled(pos2(x + dx, cy + dy), 1.65, MUTED);
                    }
                }
                let drag = interact(
                    ui,
                    grip,
                    ("grip", id),
                    "拖动排序，或按 Alt 加上下方向键移动",
                    Sense::drag(),
                )
                .on_hover_cursor(CursorIcon::Grab);
                let status = status
                    .get(&id)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(&task.status);
                row_text(&p, r, task, status);
                let body = rect(x + 44., r.top() + 2., r.width() - 44., ROW - 4.);
                let row = interact(
                    ui,
                    body,
                    ("select", id),
                    &task.title,
                    Sense::click_and_drag(),
                );
                if row.clicked() {
                    row.request_focus();
                    *out = Some(Action::Select(id));
                }
                if row.drag_started() || drag.drag_started() {
                    moving = Some(id);
                }
                for (key, sign, target) in [
                    (Key::ArrowUp, -1., i.checked_sub(1)),
                    (Key::ArrowDown, 1., (i + 1 < items.len()).then_some(i + 1)),
                ] {
                    let Some(target) = target else { continue };
                    if selected.map_or(row.has_focus() || drag.has_focus(), |chosen| chosen == id)
                        && ui.input_mut(|input| input.consume_key(Modifiers::ALT, key))
                    {
                        row.request_focus();
                        *out = Some(Action::Move(id, items[target].id));
                        ui.scroll_to_rect(r.translate(vec2(0., sign * ROW)), None);
                    }
                }
                if let (Some(from), Some(pos)) = (moving, pos) {
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    if r.contains(pos) && area.contains(pos) && from != id {
                        let down = items
                            .iter()
                            .position(|t| t.id == from)
                            .is_some_and(|j| j < i);
                        p.hline(
                            x..=r.right(),
                            if down { r.bottom() - 2. } else { r.top() + 2. },
                            (3., TEAL),
                        );
                        if released {
                            *out = Some(Action::Move(from, id));
                        }
                    }
                }
            }
            if moving.is_some()
                && !released
                && let Some(pos) = pos
                && area.contains(pos)
            {
                let dy = if pos.y < area.top() + 24. {
                    9.
                } else if pos.y > area.bottom() - 24. {
                    -9.
                } else {
                    0.
                };
                if dy != 0. {
                    ui.scroll_with_delta(vec2(0., dy));
                    ui.ctx().request_repaint();
                }
            }
        });
    if released || !child.input(|i| i.pointer.primary_down()) {
        moving = None;
    }
    child.data_mut(|d| {
        if let Some(id) = moving {
            d.insert_temp(drag_id, id);
        } else {
            d.remove::<u64>(drag_id);
        }
    });
}
pub fn home(
    ctx: &Context,
    board: &Board,
    input: &mut String,
    selected: Option<u64>,
    guide: bool,
    configured: bool,
    advice: &str,
    status: &HashMap<u64, String>,
    offers: &[Candidate],
    scan: &Discovery,
) -> Option<Action> {
    let mut out = None;
    CentralPanel::default()
        .frame(Frame::NONE.fill(CANVAS))
        .show(ctx, |ui| {
            let viewport_height = ui.available_height();
            ScrollArea::vertical()
                .id_salt("home-page")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let origin = ui.min_rect().top();
                    let w = ui.max_rect().width();
                    let x = ((w - 1080.) / 2.).max(20.);
                    let end = w - x;
                    let items: Vec<_> = board.tasks.iter().filter(|t| !t.done).collect();
                    let current = items.iter().copied().find(|t| selected == Some(t.id));
                    let edge = if current.is_some() { end - 388. } else { end };
                    header(ui, x, end, origin, &mut out);
                    let hero_extra = suggestion(ui, x, end, origin, advice, board);
                    let base = origin + hero_extra;
                    let shift = if guide && offers.is_empty() && !configured {
                        base
                    } else {
                        base + handoffs(
                            ui, x, end, base, &items, offers, scan, configured, &mut out,
                        )
                    };
                    capture(
                        ui,
                        input,
                        shift,
                        x,
                        end,
                        guide && items.is_empty(),
                        &mut out,
                    );
                    if guide {
                        guide_row(
                            ui,
                            shift,
                            x,
                            end,
                            items.is_empty(),
                            current.is_some(),
                            &mut out,
                        );
                    }
                    // 8 points above and below the guide button, 16 between capture and list otherwise.
                    let shift = if guide { shift + 16. } else { shift - 24. };
                    let list_height = if items.is_empty() {
                        240.
                    } else {
                        items.len() as f32 * ROW
                    };
                    let bottom = (origin + viewport_height - 16.).max(TOP + shift + list_height);
                    ui.expand_to_include_rect(Rect::from_min_max(
                        pos2(x, origin),
                        pos2(end, bottom + 16.),
                    ));
                    let p = ui.painter().clone();
                    label(
                        &p,
                        rect(x, 345. + shift, 150., 44.),
                        &format!("工作   {}", items.len()),
                        18.,
                        INK,
                        true,
                    );
                    let hint = if items.iter().filter(|t| t.today).count() > 4
                        || items
                            .iter()
                            .filter(|t| t.execution.step().is_some())
                            .count()
                            > 4
                    {
                        "并行工作超过 4 项，建议先收尾"
                    } else if items.is_empty() {
                        ""
                    } else {
                        "拖动排序   ·   选中后按 Alt + ↑ / ↓ 移动"
                    };
                    label(
                        &p,
                        rect(x + 104., 345. + shift, edge - x - 250., 44.),
                        hint,
                        14.,
                        MUTED,
                        false,
                    );
                    if button(
                        ui,
                        rect(edge - 136., 345. + shift, 136., 44.),
                        &format!("已完成   {}", board.tasks.len() - items.len()),
                        WHITE,
                        TEAL,
                    ) {
                        out = Some(Action::Done);
                    }
                    if items.is_empty() {
                        p.rect_filled(rect(x, TOP + shift + 16., edge - x, 220.), 24, WHITE);
                        let mut empty_ui = ui.new_child(
                            UiBuilder::new()
                                .max_rect(rect(x, (TOP + shift) + 52., edge - x, 200.))
                                .id_salt("empty_work"),
                        );
                        empty_ui.vertical_centered(|ui| {
                            ui.add_space(28.);
                            if !configured && board.tasks.is_empty() {
                                ui.label(
                                    RichText::new("想让 AI 帮你拆解第一件工作？")
                                        .font(font(18., true))
                                        .color(INK),
                                );
                                ui.label(
                                    RichText::new("先写目标和步骤；需要时再主动请求 AI 审查。")
                                        .size(15.)
                                        .color(MUTED),
                                );
                                ui.add_space(10.);
                                if ui
                                    .add_sized(
                                        [140., 42.],
                                        Button::new(RichText::new("连接模型").color(TEAL))
                                            .fill(TINT)
                                            .stroke(Stroke::new(1_f32, TEAL))
                                            .corner_radius(21),
                                    )
                                    .clicked()
                                {
                                    out = Some(Action::Connect);
                                }
                                return;
                            }
                            ui.label(
                                RichText::new(if board.tasks.is_empty() {
                                    "还没有工作"
                                } else {
                                    "今天的工作已完成"
                                })
                                .font(font(18., true))
                                .color(INK),
                            );
                            ui.add_space(6.);
                            ui.label(
                                RichText::new("点击工作查看步骤，拖动可以调整顺序。")
                                    .size(15.)
                                    .color(MUTED),
                            );
                        });
                    } else {
                        work_list(
                            ui,
                            &items,
                            selected,
                            status,
                            rect(x, TOP + shift, edge - x, bottom - (TOP + shift)),
                            &mut out,
                        );
                    }
                    if let Some(task) = current {
                        preview(ui, shift, task, end, bottom, &mut out);
                    }
                });
        });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Step;
    #[test]
    fn long_suggestion_wraps_and_page_scroll_reaches_actions() {
        for size in [vec2(900., 616.), vec2(1280., 800.)] {
            let ctx = Context::default();
            crate::setup(&ctx);
            let board = Board::default();
            let mut input = String::new();
            let advice = (0..300)
                .map(|i| format!("第{i}项：这是一段需要完整显示的中文建议。"))
                .collect::<String>();
            let frame = |input: &mut String, events| {
                ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        home(
                            ctx,
                            &board,
                            input,
                            None,
                            false,
                            false,
                            &advice,
                            &HashMap::new(),
                            &[],
                            &Discovery::default(),
                        );
                    },
                )
            };
            let out = frame(&mut input, vec![]);
            let advice_shape = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    epaint::Shape::Text(t) if t.galley.text() == advice => Some(t),
                    _ => None,
                })
                .expect("the entire advice is laid out as one wrapped galley");
            assert!(advice_shape.galley.size().y > size.y);
            frame(
                &mut input,
                vec![
                    Event::PointerMoved(pos2(size.x / 2., size.y / 2.)),
                    Event::MouseWheel {
                        unit: MouseWheelUnit::Point,
                        delta: vec2(0., -5000.),
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
            for _ in 0..30 {
                frame(&mut input, vec![]);
            }
            let out = frame(&mut input, vec![]);
            let pos = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    epaint::Shape::Text(t)
                        if t.galley.text() == "添加工作" && s.clip_rect.contains(t.pos) =>
                    {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("page scroll should reveal the add action at {size:?}"));
            frame(&mut input, vec![Event::PointerMoved(pos)]);
            frame(
                &mut input,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                }],
            );
            let mut action = None;
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    events: vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ctx| {
                    action = home(
                        ctx,
                        &board,
                        &mut input,
                        None,
                        false,
                        false,
                        &advice,
                        &HashMap::new(),
                        &[],
                        &Discovery::default(),
                    );
                },
            );
            assert_eq!(action, Some(Action::Prepare));
        }
    }
    struct Desk {
        ctx: Context,
        board: Board,
        selected: Option<u64>,
        input: String,
    }
    impl Desk {
        fn new() -> Self {
            let ctx = Context::default();
            let mut fonts = FontDefinitions::default();
            fonts.families.insert(
                FontFamily::Name("Bold".into()),
                fonts.families[&FontFamily::Proportional].clone(),
            );
            crate::theme::install(&ctx, fonts);
            let mut desk = Self {
                ctx,
                board: Board::default(),
                selected: None,
                input: String::new(),
            };
            desk.frame(vec![]);
            desk
        }
        fn fill(&mut self) {
            self.board.tasks = [11, 60, 42, 31]
                .into_iter()
                .map(|id| Task {
                    id,
                    title: format!("work {id}"),
                    today: id == 11,
                    done: id == 60,
                    steps: vec![Step {
                        text: "check".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .collect();
            self.frame(vec![]);
        }
        fn frame(&mut self, events: Vec<Event>) -> Option<Action> {
            let mut result = None;
            let _ = self.ctx.run(
                RawInput {
                    screen_rect: Some(rect(0., 0., 1240., 848.)),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    result = home(
                        ctx,
                        &self.board,
                        &mut self.input,
                        self.selected,
                        true,
                        false,
                        "Next",
                        &HashMap::new(),
                        &crate::opportunities::Discovery::default().list(&self.board),
                        &Discovery::default(),
                    );
                },
            );
            result
        }
        fn press(&mut self, pos: Pos2, pressed: bool) -> Option<Action> {
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }])
        }
        fn click(&mut self, x: f32, y: f32) -> Option<Action> {
            let pos = pos2(x, y);
            self.frame(vec![Event::PointerMoved(pos)]);
            self.press(pos, true);
            self.press(pos, false)
        }
    }
    #[test]
    fn navigation_and_capture() {
        let mut d = Desk::new();
        for (x, y, action) in [
            (804., 52., Action::Discuss),
            (922., 52., Action::Activity),
            (1025., 52., Action::FinishDay),
            (1118., 52., Action::Settings),
            (1115., 330., Action::Skip),
            (1092., 367., Action::Done),
        ] {
            assert_eq!(d.click(x, y), Some(action));
        }
        // Neither border nor hover target may bleed into the 8-point gutter.
        assert_eq!(d.click(1115., 357.), None);
        assert_eq!(d.click(975., 52.), None);
        assert_eq!(d.click(1098., 274.), Some(Action::Prepare));
        d.click(280., 274.);
        d.frame(vec![Event::Text("new work".into())]);
        assert_eq!(
            d.frame(vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE
            }]),
            Some(Action::Prepare)
        );
        assert_eq!(d.click(1098., 274.), Some(Action::Prepare));
        assert_eq!(d.click(990., 274.), Some(Action::Capture));
    }
    #[test]
    fn preview_and_order() {
        let mut d = Desk::new();
        d.fill();
        assert_eq!(d.click(280., 502.), Some(Action::Select(42)));
        assert_eq!(d.click(1128., 430.), Some(Action::Select(11)));
        assert_eq!(d.click(1088., 502.), Some(Action::Select(42)));
        d.selected = Some(42);
        d.frame(vec![]);
        assert_eq!(d.click(850., 430.), Some(Action::Toggle(42, 0)));
        assert_eq!(d.click(1061., 367.), Some(Action::Expand(42)));
        assert_eq!(d.click(1136., 367.), Some(Action::Select(42)));
        assert_eq!(d.click(280., 502.), Some(Action::Select(42)));
        assert_eq!(d.click(636., 367.), Some(Action::Done));
    }
    #[test]
    fn keyboard_order() {
        let mut d = Desk::new();
        d.fill();
        d.click(280., 502.);
        d.selected = Some(42);
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::ALT,
        };
        assert_eq!(d.frame(vec![key(Key::ArrowUp)]), Some(Action::Move(42, 11)));
        assert_eq!(
            d.frame(vec![key(Key::ArrowDown)]),
            Some(Action::Move(42, 31))
        );
    }
    #[test]
    fn copy_exact_later_step_and_page_without_mutating_selection() {
        let mut d = Desk::new();
        d.board.tasks = (1..=5)
            .map(|id| Task {
                id,
                title: format!("文档 {id}"),
                steps: vec![
                    Step {
                        text: "我来讨论".into(),
                        ..Default::default()
                    },
                    Step {
                        text: "调研验证方法".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            })
            .collect();
        d.frame(vec![]);
        d.click(145., 235.);
        d.frame(vec![]);
        assert_eq!(d.click(1080., 281.), Some(Action::Handoff(1, Some(1))));
        assert_eq!(d.click(1080., 327.), Some(Action::Handoff(2, Some(1))));
        d.click(1080., 235.);
        d.frame(vec![]);
        assert_eq!(d.click(1080., 281.), Some(Action::Handoff(4, Some(1))));
        d.click(400., 281.);
        d.frame(vec![]);
        assert_eq!(d.click(1080., 329.), Some(Action::Expand(4)));
        d.click(145., 235.);
        d.frame(vec![]);
        assert_eq!(d.click(280., 462.), Some(Action::Select(1)));
    }

    #[test]
    fn drag_by_id() {
        let mut d = Desk::new();
        d.fill();
        for (from, to, action) in [
            (430., 574., Action::Move(11, 31)),
            (574., 430., Action::Move(31, 11)),
        ] {
            let src = pos2(102., from);
            let dst = pos2(102., to);
            d.frame(vec![Event::PointerMoved(src)]);
            d.press(src, true);
            d.frame(vec![Event::PointerMoved(dst)]);
            assert_eq!(d.press(dst, false), Some(action));
        }
    }
}
