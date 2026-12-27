//! Home is an action source. The application owns selection, ordering and persistence.
use crate::{
    Action,
    model::{Board, Task},
};
use eframe::egui::*;
use std::collections::HashMap;

const INK: Color32 = Color32::from_rgb(23, 43, 51);
const MUTED: Color32 = Color32::from_rgb(81, 99, 107);
const TEAL: Color32 = Color32::from_rgb(8, 119, 111);
const LINE: Color32 = Color32::from_rgb(217, 226, 228);
const TINT: Color32 = Color32::from_rgb(228, 244, 240);

const RUST: Color32 = Color32::from_rgb(157, 75, 36);
const WHITE: Color32 = Color32::WHITE;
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
            8,
            Color32::from_rgba_unmultiplied(
                6,
                80,
                74,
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
            .rect_stroke(r, 8, Stroke::new(1.7_f32, TEAL), StrokeKind::Inside);
        if resp.gained_focus() && !ui.clip_rect().contains_rect(r) {
            resp.scroll_to_me(Some(Align::Center));
        }
    }
    resp
}
fn button(ui: &mut Ui, r: Rect, title: &str, bg: Color32, c: Color32) -> bool {
    let p = ui.painter();
    p.rect_filled(r, 9, bg);
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        title,
        font(15., bg != WHITE),
        c,
    );
    interact(ui, r, title, title, Sense::click()).clicked()
}
fn header(ui: &mut Ui, x: f32, end: f32, out: &mut Option<Action>) {
    let p = ui.painter().clone();
    let brand = pos2(x + 18., 52.);
    p.rect_filled(rect(x, 34., 36., 36.), 10, TEAL);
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
    label(&p, rect(x + 49., 30., 150., 44.), "Anchor", 23., INK, true);
    for (offset, w, title, action) in [
        (300., 118., "调整安排", Action::Discuss),
        (185., 92., "AI 动态", Action::Activity),
        (105., 62., "收工", Action::FinishDay),
        (32., 64., "设置", Action::Settings),
    ] {
        let main = offset == 300.;
        if button(
            ui,
            rect(end - offset - w / 2., 30., w, 44.),
            title,
            if main { TINT } else { WHITE },
            if main { TEAL } else { INK },
        ) {
            *out = Some(action);
        }
    }
    p.hline(x..=end, 92., (1., LINE));
}
fn suggestion(ui: &mut Ui, x: f32, end: f32, advice: &str, empty: bool) {
    use chrono::Datelike;
    let p = ui.painter().clone();
    let day = chrono::Local::now().date_naive();
    let weekday =
        ["一", "二", "三", "四", "五", "六", "日"][day.weekday().num_days_from_monday() as usize];
    label(
        &p,
        rect(x, 114., 180., 40.),
        if empty {
            "今天想做什么？"
        } else {
            "今日建议"
        },
        25.,
        INK,
        true,
    );
    p.text(
        pos2(end, 135.),
        Align2::RIGHT_CENTER,
        format!("{} 月 {} 日   星期{}", day.month(), day.day(), weekday),
        font(15., false),
        MUTED,
    );
    let text = if advice.trim().is_empty() {
        if empty {
            "粘贴收到的原话，或写下想推进的事。"
        } else {
            "选择一项工作，查看接下来要完成的步骤。"
        }
    } else {
        advice
    };
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect(x, 164., end - x, 66.))
            .id_salt("suggestion"),
    );
    child.set_clip_rect(child.max_rect());
    ScrollArea::vertical()
        .id_salt(text)
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.add(
                Label::new(RichText::new(text).size(17.).color(INK))
                    .wrap()
                    .selectable(true),
            );
        });
}

fn capture(
    ui: &mut Ui,
    input: &mut String,
    x: f32,
    end: f32,
    highlight: bool,
    out: &mut Option<Action>,
) {
    let p = ui.painter().clone();
    let id = ui.id().with("capture");
    let r = rect(x, 243., end - x, 62.);
    let active = ui.memory(|m| m.has_focus(id)) || highlight;
    if active {
        p.rect_filled(r.expand(3.), 14, TINT);
    }
    p.rect_filled(r, 11, WHITE);
    p.rect_stroke(
        r,
        11,
        Stroke::new(
            if active { 1.7_f32 } else { 1.2_f32 },
            if active { TEAL } else { LINE },
        ),
        StrokeKind::Inside,
    );
    let plus = pos2(x + 29., 274.);
    line(&p, plus, &[(-8., 0.), (8., 0.)], TEAL);
    line(&p, plus, &[(0., -8.), (0., 8.)], TEAL);
    let res = ui.put(
        rect(x + 54., 257., end - x - 180., 34.),
        TextEdit::singleline(input)
            .id(id)
            .frame(false)
            .font(FontId::proportional(17.))
            .desired_width(f32::INFINITY)
            .hint_text("例如，周五前整理测试结果，给出初步结论"),
    );
    let submit = button(
        ui,
        rect(end - 110., 252., 100., 44.),
        "添加工作",
        TEAL,
        WHITE,
    );
    if submit || (res.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
        if !input.trim().is_empty() {
            *out = Some(Action::Capture);
        }
        res.request_focus();
    }
}

fn guide_row(ui: &mut Ui, x: f32, end: f32, empty: bool, preview: bool, out: &mut Option<Action>) {
    let hint = if empty {
        "第一步    输入后按 Enter，或点击「添加工作」。"
    } else if preview {
        "勾选已完成的步骤，或点右侧「展开」讨论这项工作。"
    } else {
        "点击工作查看步骤。拖动左侧手柄可以调整顺序。"
    };
    label(
        ui.painter(),
        rect(x + 4., 310., end - x - 116., 38.),
        hint,
        15.,
        TEAL,
        false,
    );
    if button(
        ui,
        rect(end - 92., 308., 92., 40.),
        "跳过引导",
        WHITE,
        MUTED,
    ) {
        *out = Some(Action::Skip);
    }
}
fn preview(ui: &mut Ui, task: &Task, end: f32, bottom: f32, out: &mut Option<Action>) {
    let p = ui.painter().clone();
    let x = end - 352.;
    p.vline(x - 18., 350.0..=bottom, (1., LINE));
    let done = task.steps.iter().filter(|s| s.done).count();
    label(
        &p,
        rect(x + 10., 345., 159., 44.),
        &format!("步骤   {done} / {}", task.steps.len()),
        17.,
        INK,
        true,
    );
    if button(ui, rect(end - 147., 345., 96., 44.), "展开", TINT, TEAL) {
        *out = Some(Action::Expand(task.id));
    }
    let close = rect(end - 46., 345., 44., 44.);
    line(&p, close.center(), &[(-6., -6.), (6., 6.)], MUTED);
    line(&p, close.center(), &[(6., -6.), (-6., 6.)], MUTED);
    if interact(ui, close, "collapse", "收起步骤", Sense::click()).clicked() {
        *out = Some(Action::Select(task.id));
    }
    if task.steps.is_empty() {
        label(
            &p,
            rect(x + 10., TOP + 12., 338., 48.),
            "还没有步骤，展开工作后可以补充。",
            15.,
            MUTED,
            false,
        );
        return;
    }
    let area = rect(x, TOP, end - x, bottom - TOP);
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
                    if s.done { TEAL } else { MUTED },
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
    let progress_x = r.right() - 258.;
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
    let tone = if status.contains("等待") || status.starts_with('待') || status.contains("阻塞")
    {
        RUST
    } else {
        TEAL
    };
    label(
        p,
        rect(progress_x + 80., cy - 14., 112., 28.),
        status,
        14.,
        tone,
        false,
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
                if active || moving == Some(id) {
                    p.rect_filled(r.shrink2(vec2(0., 2.)), 9, TINT);
                }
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
                let body = rect(x + 44., r.top() + 2., r.width() - 124., ROW - 4.);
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
                for (up, dx, target) in [
                    (true, 80., i.checked_sub(1)),
                    (false, 40., (i + 1 < items.len()).then_some(i + 1)),
                ] {
                    let Some(target) = target else {
                        continue;
                    };
                    let arrow = rect(r.right() - dx, cy - 22., 40., 44.);
                    let sign = if up { -1. } else { 1. };
                    line(
                        &p,
                        arrow.center(),
                        &[(-5., -sign * 2.), (0., sign * 3.), (5., -sign * 2.)],
                        MUTED,
                    );
                    let key = if up { Key::ArrowUp } else { Key::ArrowDown };
                    let click = interact(
                        ui,
                        arrow,
                        ("shift", id, up),
                        if up { "上移" } else { "下移" },
                        Sense::click(),
                    )
                    .clicked();
                    let keyboard = selected
                        .map_or(row.has_focus() || drag.has_focus(), |chosen| chosen == id)
                        && ui.input_mut(|input| input.consume_key(Modifiers::ALT, key));
                    if click || keyboard {
                        row.request_focus();
                        *out = Some(Action::Move(id, items[target].id));
                        ui.scroll_to_rect(r.translate(vec2(0., sign * ROW)), None);
                    }
                }
                p.hline(x..=r.right(), r.bottom() - 1., (1., LINE));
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
) -> Option<Action> {
    let mut out = None;
    CentralPanel::default()
        .frame(Frame::NONE.fill(WHITE))
        .show(ctx, |ui| {
            let w = ui.max_rect().width();
            let x = ((w - 1080.) / 2.).max(20.);
            let end = w - x;
            let bottom = ui.max_rect().bottom() - 42.;
            let items: Vec<_> = board.tasks.iter().filter(|t| !t.done).collect();
            let current = items.iter().copied().find(|t| selected == Some(t.id));
            let edge = if current.is_some() { end - 388. } else { end };
            header(ui, x, end, &mut out);
            suggestion(ui, x, end, advice, items.is_empty());
            capture(ui, input, x, end, guide && items.is_empty(), &mut out);
            if guide {
                guide_row(ui, x, end, items.is_empty(), current.is_some(), &mut out);
            }
            let p = ui.painter().clone();
            label(
                &p,
                rect(x, 345., 150., 44.),
                &format!("工作   {}", items.len()),
                18.,
                INK,
                true,
            );
            let hint = if items.iter().filter(|t| t.today).count() > 4 {
                "并行工作超过 4 项，建议先收尾"
            } else if items.is_empty() {
                ""
            } else {
                "拖动排序   ·   选中后按 Alt + ↑ / ↓ 移动"
            };
            label(
                &p,
                rect(x + 104., 345., edge - x - 250., 44.),
                hint,
                14.,
                MUTED,
                false,
            );
            if button(
                ui,
                rect(edge - 136., 345., 136., 44.),
                &format!("已完成   {}", board.tasks.len() - items.len()),
                WHITE,
                TEAL,
            ) {
                out = Some(Action::Done);
            }
            p.hline(x..=edge, TOP - 1., (1., LINE));
            if items.is_empty() {
                let mut empty_ui = ui.new_child(
                    UiBuilder::new()
                        .max_rect(rect(x, TOP + 52., edge - x, 200.))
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
                            RichText::new(
                                "连接模型后，添加时会先预览步骤和汇报节点。也可以先在本地记录。",
                            )
                            .size(15.)
                            .color(MUTED),
                        );
                        ui.add_space(10.);
                        if ui
                            .add_sized(
                                [140., 42.],
                                Button::new(RichText::new("连接模型").color(TEAL))
                                    .fill(TINT)
                                    .corner_radius(9),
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
                    rect(x, TOP, edge - x, bottom - TOP),
                    &mut out,
                );
            }
            if let Some(task) = current {
                preview(ui, task, end, bottom, &mut out);
            }
        });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Step;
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
            ctx.set_fonts(fonts);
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
            (860., 52., Action::Discuss),
            (975., 52., Action::Activity),
            (1055., 52., Action::FinishDay),
            (1128., 52., Action::Settings),
            (1115., 330., Action::Skip),
            (1092., 367., Action::Done),
        ] {
            assert_eq!(d.click(x, y), Some(action));
        }
        assert_eq!(d.click(1098., 274.), None);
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
            Some(Action::Capture)
        );
        assert_eq!(d.click(1098., 274.), Some(Action::Capture));
    }
    #[test]
    fn preview_and_order() {
        let mut d = Desk::new();
        d.fill();
        assert_eq!(d.click(280., 502.), Some(Action::Select(42)));
        assert_eq!(d.click(1128., 430.), Some(Action::Move(11, 42)));
        assert_eq!(d.click(1088., 502.), Some(Action::Move(42, 11)));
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
