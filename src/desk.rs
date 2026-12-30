//! Home actions and application routing. Keep transient UI separate from user records.
use super::*;
use crate::dialogs::{primary, quiet, secondary};
use crate::theme::{BLUE, INK, LINE, MUTED, PALE, RUST, WHITE};
use std::collections::HashMap;
#[derive(Default)]
pub(crate) struct Capture {
    raw: String,
    category: String,
    names: Vec<String>,
    chosen: Option<(String, remote::Pane)>,
    summary: String,
    asking: Option<mpsc::Receiver<Result<String, String>>>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    preparing: bool,
    feedback: String,
    note: String,
    draft: Option<Task>,
    error: String,
    review: crate::review::Review,
    dragging: Option<usize>,
    focus_step: Option<usize>,
    summary_steps: Vec<Step>,
    confirm_leave: bool,
    close_window: bool,
}
impl Capture {
    pub(crate) fn active(&self) -> bool {
        self.preparing || !self.raw.is_empty()
    }
    pub(crate) fn has_unsaved(&self) -> bool {
        self.draft.as_ref().is_some_and(|t| {
            !t.title.trim().is_empty()
                || t.steps
                    .iter()
                    .any(|s| !s.text.trim().is_empty() || !s.detail.trim().is_empty())
        }) || !self.feedback.trim().is_empty()
    }
    pub(crate) fn request_window_close(&mut self) {
        self.confirm_leave = true;
        self.close_window = true;
    }
}

fn first_action(t: &Task) -> &str {
    t.steps
        .iter()
        .find(|s| !s.done)
        .map(|s| s.text.as_str())
        .unwrap_or(&t.next)
}
fn actual_steps(steps: &[Step]) -> Vec<Step> {
    steps
        .iter()
        .filter(|s| !s.text.trim().is_empty())
        .cloned()
        .collect()
}
fn summary_is_stale(recorded: &[Step], current: &[Step]) -> bool {
    recorded != actual_steps(current)
}
fn merge_review_steps(original: &[Step], reviewed: &[Step]) -> Vec<Step> {
    let mut result = Vec::new();
    let mut next = reviewed.iter().peekable();
    for old in original {
        if old.text.trim().is_empty() {
            result.push(old.clone());
            continue;
        }
        while next.peek().is_some_and(|step| *step != old) {
            result.push(next.next().unwrap().clone());
        }
        if let Some(step) = next.next() {
            result.push(step.clone());
        } else {
            result.push(old.clone());
        }
    }
    result.extend(next.cloned());
    result
}
fn move_step(steps: &mut Vec<Step>, from: usize, to: usize) {
    if from < steps.len() && to < steps.len() && from != to {
        let step = steps.remove(from);
        steps.insert(to, step);
    }
}
fn advice(b: &Board, offers: &[opportunities::Candidate]) -> String {
    let unfinished = || b.tasks.iter().filter(|t| !t.done);
    if let Some(t) = unfinished().find(|t| t.execution.review().is_some()) {
        return format!("「{}」已有交付，先核对结果，再决定是否记入成果。", t.title);
    }
    let human = unfinished().find(|t| {
        t.execution.step().is_none()
            && !opportunities::waiting(t)
            && !offers
                .iter()
                .any(|c| c.task == t.id && c.step == t.steps.iter().position(|s| !s.done))
    });
    if let Some(first) = offers.iter().find(|c| c.pending_run.is_none()) {
        let mut s = format!("先让 AI {}。", first.action.trim_end_matches('。'));
        if let Some(t) = unfinished().find(|t| t.id == first.task && !t.report_at.is_empty()) {
            s.push_str(t.report_at.trim_end_matches('。'));
            s.push('。');
        }
        if let Some(x) = human {
            s.push_str(&format!("你可以继续「{}」。", x.title));
        }
        return s;
    }
    match human {
        Some(t) if !t.report_at.is_empty() => format!("先推进「{}」。{}", t.title, t.report_at),
        Some(t) if !first_action(t).is_empty() => format!(
            "先推进「{}」，从{}开始。",
            t.title,
            first_action(t).trim_end_matches('。')
        ),
        Some(t) => format!("先为「{}」定一个可以验证的步骤。", t.title),
        None if offers.iter().any(|c| c.pending_run.is_some()) => {
            "指令已复制，等待 Codex 接手。若还没发送，请粘贴到对应会话。".into()
        }
        None if unfinished().next().is_some() => {
            "先核对等待条件和执行回报，暂时不用增加并行工作。".into()
        }
        None => String::new(),
    }
}
impl Anchor {
    pub(crate) fn forget_view(&mut self) {
        self.opportunities = Default::default();
        self.discussion = Default::default();
        self.work = Default::default();
        self.capture = Default::default();
        self.bridge = Default::default();
        self.herdr = Default::default();
        self.open_work = None;
        self.selected = None;
        self.draft = Default::default();
        self.history.clear();
        self.buffer.clear();
        self.answer.clear();
        self.question.clear();
        self.pending = None;
    }
    pub(crate) fn move_work(&mut self, from: u64, to: u64) {
        let mut b = self.board.clone();
        let pos = |id| b.tasks.iter().position(|t| !t.done && t.id == id);
        if let (Some(x), Some(y)) = (pos(from), pos(to)) {
            if x == y {
                return;
            }
            let item = b.tasks.remove(x);
            b.tasks.insert(y, item);
            if let Some(first) = b.tasks.iter_mut().find(|t| !t.done) {
                first.today = true;
                b.current = first.id;
            }
            self.commit(b);
        }
    }
    pub(crate) fn toggle_step(&mut self, id: u64, i: usize) {
        let mut b = self.board.clone();
        if let Some(t) = b.tasks.iter_mut().find(|t| t.id == id && !t.done) {
            if t.execution.step() == Some(i) {
                self.act(Action::Expand(id));
                return;
            }
            if let Some(s) = t.steps.get_mut(i) {
                s.done = !s.done;
                t.next = t
                    .steps
                    .iter()
                    .find(|s| !s.done)
                    .map(|s| s.text.clone())
                    .unwrap_or_default();
                if !t.steps.is_empty() && t.execution.step().is_none() {
                    t.status = if t.next.is_empty() {
                        "待总结"
                    } else {
                        "推进中"
                    }
                    .into();
                }
                self.commit(b);
            }
        }
    }
    pub(crate) fn route_reports(&mut self, reports: Vec<Update>) {
        self.updates.clear();
        self.route_from("", reports);
    }
    pub(crate) fn route_from(&mut self, server: &str, reports: Vec<Update>) {
        if !server.is_empty() && !self.config.servers.iter().any(|a| a == server) {
            return;
        }
        let mut b = self.board.clone();
        for u in reports {
            if execution::tracked(&u) {
                if let Some(t) = b.tasks.iter_mut().find(|t| !t.done && t.id == u.task_id) {
                    let seq = t.execution.sequence();
                    if t.take_report(server, &u) {
                        self.remote.mismatch.remove(&t.id);
                        let phase = u.id.split('.').nth(2).unwrap_or("");
                        if matches!(phase, "progress" | "blocked" | "finished") {
                            t.context.push((
                                format!("执行进展 · {}", t.execution.status()),
                                format!("{}\n下一步：{}", u.summary.trim(), u.next.trim()),
                            ));
                        }
                    } else if !t.execution.run().is_empty()
                        && t.execution.review().is_none()
                        && u.id.split('.').next() == Some(t.execution.run())
                        && u.id
                            .split('.')
                            .nth(1)
                            .and_then(|s| s.parse::<u32>().ok())
                            .is_some_and(|n| n > seq)
                    {
                        self.remote
                            .mismatch
                            .insert(t.id, t.execution.run().to_string());
                    }
                }
            } else if server.is_empty()
                && (u.task_id == 0 || b.tasks.iter().any(|t| t.id == u.task_id && !t.done))
            {
                self.updates.push(u);
            }
        }
        // A progress event must never dismiss an editor, count as approval or publish a report.
        if b != self.board {
            match self.store.save(&b) {
                Ok(()) => {
                    if let Err(e) = task_notes::sync(self.store.root(), &self.board, &b, false) {
                        self.error = e;
                    }
                    self.board = b;
                }
                Err(e) => self.error = e,
            }
        }
    }
    fn remove_work(&mut self, id: u64) {
        let mut b = self.board.clone();
        b.tasks.retain(|t| t.id != id);
        if self.commit(b) {
            self.forget_view();
            self.updates.retain(|u| u.task_id != id);
            self.notice = "工作及其本地对话已删除".into();
        }
    }
    fn save_capture(&mut self, mut t: Task) {
        let mut b = self.board.clone();
        t.steps
            .retain(|s| !s.text.trim().is_empty() || !s.detail.trim().is_empty());
        if !t.steps.is_empty() {
            t.next = t
                .steps
                .iter()
                .find(|s| !s.done)
                .map(|s| s.text.clone())
                .unwrap_or_default();
        }
        // Never reuse a deleted row's ID for delayed reports.
        let id = chrono::Utc::now().timestamp_micros() as u64;
        t.id = id.max(
            b.tasks
                .iter()
                .map(|x| x.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1),
        );
        t.today = true;
        t.category = self.capture.category.clone();
        if !self.capture.feedback.trim().is_empty() {
            t.context
                .push(("本次安排要求".into(), self.capture.feedback.clone()));
        }
        if !self.capture.raw.is_empty() {
            t.context
                .push((self.capture.raw.clone(), "已记录工作要求".into()));
        }
        if let Some((alias, pane)) = &self.capture.chosen {
            t.target = Some(link::Target {
                server: alias.clone(),
                pane: pane.id.clone(),
                thread: String::new(),
            });
            if !self.capture.summary.is_empty() {
                t.context.push((
                    format!(
                        "Codex 摘要 · {} · {}",
                        self.capture.category,
                        pane.display_name(alias)
                    ),
                    self.capture.summary.clone(),
                ));
            }
        }
        if !t
            .plan_history
            .iter()
            .any(|entry| entry.starts_with("初始方案\n"))
        {
            t.plan_history
                .insert(0, format!("初始方案\n{}", t.plan_snapshot()));
        }
        let id = t.id;
        b.tasks.push(t);
        self.capture
            .cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.capture.asking = None;
        if self.commit(b) {
            self.selected = Some(id);
            self.capture = Default::default();
            self.input.clear();
        }
    }
    pub(crate) fn prepare_capture(&mut self) {
        let raw = self.input.trim().to_string();
        self.capture = Capture {
            category: preferences::classify(&raw),
            names: preferences::categories(self.store.root()),
            draft: Some(Task {
                title: raw.clone(),
                status: "待推进".into(),
                steps: vec![Step::default(); 5],
                ..Default::default()
            }),
            raw,
            preparing: true,
            ..Default::default()
        };
    }
    pub(crate) fn begin_capture(&mut self) {
        if self.input.trim().is_empty() {
            self.notice = "写下一件想推进的工作".into();
            return;
        }
        self.prepare_capture();
        self.keep_raw();
    }
    fn keep_raw(&mut self) {
        self.capture.summary.clear();
        self.capture.chosen = None;
        self.capture.feedback.clear();
        let raw = &self.capture.raw;
        self.save_capture(Task {
            title: raw.chars().take(64).collect(),
            why: if raw.chars().count() > 64 {
                raw.clone()
            } else {
                String::new()
            },
            status: "待推进".into(),
            ..Default::default()
        });
    }
    fn manual_capture_page(&mut self, ctx: &Context) {
        if let Some(rx) = &self.capture.asking {
            ctx.request_repaint_after(Duration::from_millis(150));
            match rx.try_recv() {
                Ok(result) => {
                    self.capture.asking = None;
                    match result {
                        Ok(text) => self.capture.summary = text,
                        Err(e) => self.capture.error = e,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.capture.asking = None;
                    self.capture.error = "询问中断，请重试。".into();
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut save = false;
        let mut back = false;
        let mut ask = false;
        if !self.capture.confirm_leave
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            back = true;
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(crate::theme::CANVAS))
            .show(ctx, |ui| {
                let outer = ui.available_rect_before_wrap().shrink2(vec2(24., 24.));
                let bounds = Rect::from_center_size(
                    outer.center(),
                    vec2(outer.width().min(900.), outer.height()),
                );
                ui.painter()
                    .rect_filled(bounds.expand2(vec2(18., 8.)), 24, WHITE);
                ui.scope_builder(UiBuilder::new().max_rect(bounds), |ui| {
                    TopBottomPanel::bottom("capture-footer")
                        .resizable(false)
                        .frame(
                            Frame::new()
                                .fill(WHITE)
                                .inner_margin(Margin::symmetric(4, 10)),
                        )
                        .show_inside(ui, |ui| {
                            let c = &self.capture;
                            let ready = c.draft.as_ref().is_some_and(|t| {
                                !t.title.trim().is_empty()
                                    && t.steps.iter().all(|s| {
                                        !s.text.trim().is_empty() || s.detail.trim().is_empty()
                                    })
                            });
                            ui.horizontal(|ui| {
                                if ui.add_enabled_ui(ready, |ui| primary(ui, "保存工作")).inner
                                {
                                    save = true;
                                }
                                if secondary(ui, "返回首页") {
                                    back = true;
                                }
                                if c.draft.as_ref().is_some_and(|t| {
                                    t.steps.iter().any(|s| {
                                        s.text.trim().is_empty() && !s.detail.trim().is_empty()
                                    })
                                }) {
                                    ui.colored_label(
                                        RUST,
                                        "有步骤保留了说明，请填写步骤名称或删除该行。",
                                    );
                                }
                            });
                        });
                    ScrollArea::vertical().show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(8., 10.);
                        ui.label(
                            RichText::new("新建工作")
                                .font(FontId::new(32., FontFamily::Name("Display".into())))
                                .color(INK),
                        );
                        ui.label("先确定目标和步骤；需要时可以询问 Codex 或请求 AI 审查。");
                        let c = &mut self.capture;
                        let t = c.draft.get_or_insert_with(|| Task {
                            status: "待推进".into(),
                            ..Default::default()
                        });
                        if ui
                            .add_sized(
                                [ui.available_width(), 40.],
                                TextEdit::singleline(&mut t.title)
                                    .hint_text(RichText::new("工作目标").color(crate::theme::HINT))
                                    .margin(Margin::symmetric(14, 9)),
                            )
                            .changed()
                        {
                            c.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                            c.asking = None;
                            c.summary.clear();
                            c.error.clear();
                            c.raw = t.title.clone();
                        }
                        ui.horizontal(|ui| {
                            ui.label("任务类型");
                            ComboBox::from_id_salt("manual_category")
                                .selected_text(&c.category)
                                .show_ui(ui, |ui| {
                                    for name in &c.names {
                                        ui.selectable_value(&mut c.category, name.clone(), name);
                                    }
                                });
                        });
                        t.category = c.category.clone();
                        ui.label("工作步骤（空行不会保存）");
                        ui.label(
                            RichText::new("拖动左侧手柄排序；也可在步骤中按 Alt + ↑ / ↓ 移动。")
                                .size(14.)
                                .color(MUTED),
                        );
                        let mut remove = None;
                        let mut move_row = None;
                        let mut focus = None;
                        let step_count = t.steps.len();
                        for (i, step) in t.steps.iter_mut().enumerate() {
                            ui.push_id(i, |ui| {
                                let row = ui.horizontal(|ui| {
                                    let handle = ui
                                        .add(Label::new("☰").sense(Sense::click_and_drag()))
                                        .on_hover_cursor(CursorIcon::Grab)
                                        .on_hover_text("拖动排序；也可聚焦步骤后按 Alt 加方向键");
                                    handle.widget_info(|| {
                                        WidgetInfo::labeled(
                                            WidgetType::Button,
                                            true,
                                            format!("步骤 {} 排序：按 Alt 加上下方向键", i + 1),
                                        )
                                    });
                                    if handle.drag_started() {
                                        c.dragging = Some(i);
                                    }
                                    let input = ui.add_sized(
                                        [260., 40.],
                                        TextEdit::singleline(&mut step.text)
                                            .hint_text(
                                                RichText::new(format!("步骤 {}", i + 1))
                                                    .color(crate::theme::HINT),
                                            )
                                            .margin(Margin::symmetric(14, 9)),
                                    );
                                    if c.focus_step == Some(i) {
                                        input.request_focus();
                                        c.focus_step = None;
                                    }
                                    if input.has_focus() || handle.has_focus() {
                                        if i > 0
                                            && ui.input_mut(|keys| {
                                                keys.consume_key(Modifiers::ALT, Key::ArrowUp)
                                            })
                                        {
                                            move_row = Some((i, i - 1));
                                        }
                                        if i + 1 < step_count
                                            && ui.input_mut(|keys| {
                                                keys.consume_key(Modifiers::ALT, Key::ArrowDown)
                                            })
                                        {
                                            move_row = Some((i, i + 1));
                                        }
                                    }
                                    if ui
                                        .add_enabled_ui(!step.text.trim().is_empty(), |ui| {
                                            quiet(ui, "细化")
                                        })
                                        .inner
                                    {
                                        focus = Some(i);
                                    }
                                    if quiet(ui, "删除") {
                                        remove = Some(i);
                                    }
                                });
                                if ui.input(|input| input.pointer.any_released())
                                    && ui.rect_contains_pointer(row.response.rect)
                                {
                                    if let Some(from) = c.dragging {
                                        move_row = Some((from, i));
                                    }
                                }
                                if !step.detail.trim().is_empty() {
                                    ui.label(RichText::new(&step.detail).size(14.).color(MUTED));
                                }
                            });
                        }
                        if c.dragging.is_some()
                            && let Some(pos) = ui.input(|input| input.pointer.interact_pos())
                        {
                            let clip = ui.clip_rect();
                            if clip.contains(pos) {
                                let dy = if pos.y < clip.top() + 32. {
                                    9.
                                } else if pos.y > clip.bottom() - 32. {
                                    -9.
                                } else {
                                    0.
                                };
                                if dy != 0. {
                                    ui.scroll_with_delta(vec2(0., dy));
                                    ui.ctx().request_repaint();
                                }
                            }
                        }
                        if ui.input(|input| input.pointer.any_released()) {
                            c.dragging = None;
                        }
                        if let Some(i) = remove {
                            t.steps.remove(i);
                        }
                        if let Some((from, to)) = move_row {
                            move_step(&mut t.steps, from, to);
                            c.focus_step = Some(to);
                            ui.ctx().request_repaint();
                        }
                        if secondary(ui, "添加空步骤") {
                            t.steps.push(Step::default());
                        }
                        ui.separator();
                        ui.label("补充要求");
                        ui.add(
                            TextEdit::multiline(&mut c.feedback)
                                .desired_rows(2)
                                .desired_width(f32::INFINITY)
                                .margin(12),
                        );
                        if !c.feedback.trim().is_empty() && ui.button("记入类型偏好").clicked()
                        {
                            c.note =
                                preferences::remember(self.store.root(), &c.category, &c.feedback)
                                    .unwrap_or_else(|e| e);
                        }
                        ui.label(&c.note);
                        ui.collapsing("可选：询问 Codex", |ui| {
                            let before = c
                                .chosen
                                .as_ref()
                                .map(|(a, p)| (a.clone(), p.id.clone(), p.terminal_id.clone()));
                            self.remote
                                .planning_panes(ui, &self.config.servers, &mut c.chosen);
                            let after = c
                                .chosen
                                .as_ref()
                                .map(|(a, p)| (a.clone(), p.id.clone(), p.terminal_id.clone()));
                            if before != after {
                                c.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                                c.asking = None;
                                c.summary.clear();
                            }
                            if c.chosen.is_some()
                                && c.asking.is_none()
                                && ui.button("询问当前进展").clicked()
                            {
                                ask = true;
                            }
                            if c.asking.is_some() && ui.button("取消等待").clicked() {
                                c.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                                c.asking = None;
                            }
                            if c.asking.is_some() {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label("正在等待 Codex 摘要；取消等待不会撤回已发送的提问。");
                                });
                            }
                            if !c.summary.is_empty() {
                                if summary_is_stale(&c.summary_steps, &t.steps) {
                                    ui.colored_label(
                                        RUST,
                                        "该摘要来自此前计划，步骤已变化，请重新核对。",
                                    );
                                }
                                ui.label("Codex 摘要（请核对）");
                                ui.label(&c.summary);
                            }
                        });
                        if !c.error.is_empty() {
                            ui.colored_label(RUST, &c.error);
                        }
                        let mut review_task = t.clone();
                        review_task.steps = actual_steps(&t.steps);
                        if !c.summary.is_empty() {
                            review_task
                                .context
                                .push(("Codex 摘要".into(), c.summary.clone()));
                        }
                        if !c.feedback.trim().is_empty() {
                            review_task
                                .context
                                .push(("本次安排要求".into(), c.feedback.clone()));
                        }
                        let focus = focus.map(|i| {
                            t.steps[..i]
                                .iter()
                                .filter(|s| !s.text.trim().is_empty())
                                .count()
                        });
                        let reviewed = ui
                            .add_enabled_ui(
                                t.steps.iter().all(|s| {
                                    !s.text.trim().is_empty() || s.detail.trim().is_empty()
                                }),
                                |ui| {
                                    c.review.ui(
                                        ui,
                                        &review_task,
                                        &self.config,
                                        self.store.root(),
                                        &self.board.memory,
                                        focus,
                                    )
                                },
                            )
                            .inner;
                        if let Some(mut updated) = reviewed {
                            updated.steps = merge_review_steps(&t.steps, &updated.steps);
                            updated
                                .context
                                .retain(|(kind, _)| kind != "Codex 摘要" && kind != "本次安排要求");
                            *t = updated;
                        }
                    })
                });
            });
        if ask {
            if let Some((alias, pane)) = self.capture.chosen.clone() {
                self.capture.summary.clear();
                self.capture.error.clear();
                self.capture.cancel = Default::default();
                let cancel = self.capture.cancel.clone();
                let task = self.capture.draft.clone().unwrap_or_default();
                self.capture.summary_steps = actual_steps(&task.steps);
                let raw =
                    serde_json::json!({"目标":task.title,"用户步骤":actual_steps(&task.steps)})
                        .to_string();
                let (tx, rx) = mpsc::channel();
                self.capture.asking = Some(rx);
                std::thread::spawn(move || {
                    let _ = tx.send(remote::ask(&alias, &pane, &raw, &cancel));
                });
            }
        }
        if save {
            if let Some(mut t) = self.capture.draft.clone() {
                t.next = t
                    .steps
                    .iter()
                    .find(|s| !s.done)
                    .map(|s| s.text.clone())
                    .unwrap_or_default();
                self.save_capture(t);
            }
        } else if back && self.capture.has_unsaved() {
            self.capture.confirm_leave = true;
        } else if back {
            self.capture
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
            self.capture = Default::default();
        }
        if self.capture.confirm_leave {
            let response = Modal::new(Id::new("discard-capture")).show(ctx, |ui| {
                ui.heading("放弃未保存的工作？");
                ui.label("目标和步骤尚未保存。");
                ui.horizontal(|ui| {
                    if secondary(ui, "继续编辑") {
                        self.capture.confirm_leave = false;
                        self.capture.close_window = false;
                    }
                    if crate::dialogs::danger(ui, "放弃并返回") {
                        self.capture
                            .cancel
                            .store(true, std::sync::atomic::Ordering::Relaxed);
                        let close_window = self.capture.close_window;
                        self.capture = Default::default();
                        if close_window {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                    }
                });
            });
            if response.should_close() {
                self.capture.confirm_leave = false;
                self.capture.close_window = false;
            }
        }
    }
    #[cfg(feature = "qa")]
    pub(crate) fn sample_capture(&mut self, failure: bool) {
        let mut draft = self.board.tasks.first().cloned().unwrap_or_else(|| Task {
            title: "整理首轮响应时间测试结果".into(),
            ..Default::default()
        });
        draft.id = 0;
        draft.execution = Default::default();
        while draft.steps.len() < 5 {
            draft.steps.push(Step::default());
        }
        self.capture = Capture {
            raw: "整理首轮响应时间测试结果，例会前给出一页摘要。".into(),
            category: "测试验证".into(),
            names: preferences::categories(self.store.root()),
            preparing: true,
            draft: Some(draft),
            error: if failure {
                "连接超时，请检查网络或模型服务后重试。".into()
            } else {
                String::new()
            },
            ..Default::default()
        };
    }
    pub(crate) fn desktop(&mut self, ctx: &Context) {
        let reminders: Vec<_> = self
            .board
            .tasks
            .iter()
            .filter(|t| !t.done)
            .filter_map(|t| {
                let label = match t.execution.status() {
                    "已阻塞" => "执行受阻，需要处理",
                    "待我确认" => "已交付，等待验收",
                    "状态未知" => "超过 24 小时没有进展",
                    _ => return None,
                };
                Some((t.id, t.title.clone(), label))
            })
            .collect();
        let mut open_reminder = None;
        if self.panel.is_none()
            && self.open_work.is_none()
            && !self.capture.preparing
            && self.capture.raw.is_empty()
            && !reminders.is_empty()
        {
            TopBottomPanel::top("execution_reminders").show(ctx, |ui| {
                ScrollArea::vertical().max_height(68.).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (id, title, label) in &reminders {
                            if ui.button(format!("{title} · {label}")).clicked() {
                                open_reminder = Some(*id);
                            }
                        }
                    });
                });
            });
        }
        if let Some(id) = open_reminder {
            self.act(Action::Expand(id));
        }
        if !self.error.is_empty()
            || (self.panel.is_none()
                && (!self.notice.is_empty()
                    || !self.updates.is_empty() && self.open_work.is_none()))
        {
            TopBottomPanel::bottom("feedback")
                .frame(
                    Frame::NONE
                        .fill(PALE)
                        .inner_margin(Margin::symmetric(24, 9))
                        .stroke(Stroke::new(1_f32, LINE)),
                )
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if !self.error.is_empty() {
                            ui.colored_label(RUST, format!("操作未完成  ·  {}", self.error));
                            if quiet(ui, "知道了") {
                                self.error.clear();
                            }
                        } else if !self.notice.is_empty() {
                            ui.colored_label(BLUE, &self.notice);
                            if quiet(ui, "知道了") {
                                self.notice.clear();
                            }
                        } else if quiet(ui, &format!("{} 条汇报待确认", self.updates.len())) {
                            self.act(Action::Activity);
                        }
                    });
                });
        }
        let deletion = if let Some(Action::Delete(id)) = self.panel {
            Some(id)
        } else {
            None
        };
        if self.panel.is_some() && deletion.is_none() {
            self.dialog(ctx);
            return;
        }
        if let Some(id) = self.open_work {
            self.work_ui(ctx, id);
        } else if self.capture.preparing || !self.capture.raw.is_empty() {
            self.manual_capture_page(ctx);
        } else {
            self.opportunities.update(&self.board);
            let offers = self.opportunities.list(&self.board);
            let statuses: HashMap<_, _> = self
                .board
                .tasks
                .iter()
                .filter_map(|t| {
                    let status = t.execution.status();
                    if !status.is_empty() {
                        Some((t.id, status.to_string()))
                    } else if offers.iter().any(|r| r.task == t.id) {
                        Some((t.id, "可交给 AI".into()))
                    } else {
                        None
                    }
                })
                .collect();
            let mut tip = advice(&self.board, &offers);
            if let Some(t) = self
                .board
                .tasks
                .iter()
                .find(|t| !t.done && self.config.timeline.pending(t.id))
            {
                tip = format!("「{}」还有领导追问待回应。{}", t.title, tip);
            }
            if !self.config.endpoint.is_empty() && self.board.tasks.is_empty() {
                tip = "写下目标，自己安排步骤；需要时再请 AI 审查。".into();
            }
            if let Some(a) = ui::home(
                ctx,
                &self.board,
                &mut self.input,
                self.selected,
                self.guide.is_some(),
                !self.config.endpoint.is_empty(),
                &tip,
                &statuses,
                &offers,
                &self.opportunities,
            ) {
                match a {
                    Action::Scan => self.opportunities.start(ctx, &self.board, &self.config),
                    Action::Handoff(id, i) => {
                        if let Some(c) = offers.iter().find(|r| r.task == id && r.step == i) {
                            self.handoff(ctx, c);
                        }
                    }
                    other => self.act(other),
                }
            } else if self.selected.is_some()
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
            {
                self.selected = None;
            }
        }
        if let Some(id) = deletion {
            let r = Modal::new(Id::new("delete_work"))
                .frame(
                    Frame::window(&ctx.style())
                        .inner_margin(24)
                        .corner_radius(16),
                )
                .show(ctx, |ui| {
                    ui.set_width(416.);
                    ui.spacing_mut().item_spacing = vec2(12., 14.);
                    ui.heading("删除这项工作？");
                    if let Some(t) = self.board.tasks.iter().find(|t| t.id == id) {
                        ui.label(&t.title);
                    }
                    ui.colored_label(
                        MUTED,
                        "将同时删除本地对话、上下文文档（含手写笔记）、步骤和执行关联。已确认的汇报记录和外部文件会保留。",
                    );
                    ui.add_space(6.);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if dialogs::danger(ui, "确认删除") {
                            self.remove_work(id);
                        }
                        if secondary(ui, "取消") {
                            self.panel = None;
                        }
                    });
                });
            if r.should_close() {
                self.panel = None;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires isolated ANCHOR_DATA_DIR and CODEX_HOME"]
    fn five_blank_rows_filter_and_keyboard_reorder_without_losing_details() {
        let root = std::path::PathBuf::from(std::env::var_os("ANCHOR_DATA_DIR").unwrap());
        assert!(!root.exists());
        assert_eq!(
            std::env::var_os("CODEX_HOME").map(std::path::PathBuf::from),
            Some(root.clone())
        );
        assert_eq!(
            root.parent().unwrap().canonicalize().unwrap(),
            std::path::Path::new("target").canonicalize().unwrap()
        );
        let mut app = Anchor::new();
        app.prepare_capture();
        assert_eq!(app.capture.draft.as_ref().unwrap().steps.len(), 5);
        assert!(!app.capture.has_unsaved());
        let task = app.capture.draft.as_mut().unwrap();
        task.title = "计划".into();
        task.steps[0] = Step {
            text: "第一步".into(),
            detail: "原有说明".into(),
            ..Default::default()
        };
        task.steps[1].text = "第二步".into();
        let ctx = Context::default();
        setup(&ctx);
        let frame = |app: &mut Anchor, events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.))),
                    events,
                    ..Default::default()
                },
                |ctx| app.manual_capture_page(ctx),
            )
        };
        let out = frame(&mut app, vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                epaint::Shape::Text(t) if t.galley.text() == "第一步" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        for pressed in [true, false] {
            frame(
                &mut app,
                vec![
                    eframe::egui::Event::PointerMoved(pos),
                    eframe::egui::Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        frame(
            &mut app,
            vec![eframe::egui::Event::Key {
                key: Key::ArrowDown,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::ALT,
            }],
        );
        let task = app.capture.draft.as_ref().unwrap();
        assert_eq!(task.steps[0].text, "第二步");
        assert_eq!(task.steps[1].text, "第一步");
        assert_eq!(task.steps[1].detail, "原有说明");
        assert_eq!(actual_steps(&task.steps).len(), 2);
        let out = frame(&mut app, vec![]);
        let shape_pos = |needle: &str| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    epaint::Shape::Text(t) if t.galley.text() == needle => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap()
        };
        let from = shape_pos("☰");
        let to = shape_pos("第一步");
        frame(
            &mut app,
            vec![
                eframe::egui::Event::PointerMoved(from),
                eframe::egui::Event::PointerButton {
                    pos: from,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        frame(&mut app, vec![eframe::egui::Event::PointerMoved(to)]);
        frame(
            &mut app,
            vec![eframe::egui::Event::PointerButton {
                pos: to,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        let task = app.capture.draft.as_ref().unwrap();
        assert_eq!(task.steps[0].text, "第一步");
        assert_eq!(task.steps[0].detail, "原有说明");
        let saved = task.clone();
        app.save_capture(saved);
        assert_eq!(app.board.tasks[0].steps.len(), 2);
        assert_eq!(app.board.tasks[0].steps[0].detail, "原有说明");
    }
    #[test]
    #[ignore = "requires isolated ANCHOR_DATA_DIR and CODEX_HOME"]
    fn capture_exit_protects_draft_and_window_close() {
        let root = std::path::PathBuf::from(std::env::var_os("ANCHOR_DATA_DIR").unwrap());
        assert!(!root.exists());
        assert_eq!(
            std::env::var_os("CODEX_HOME").map(std::path::PathBuf::from),
            Some(root.clone())
        );
        assert_eq!(
            root.parent().unwrap().canonicalize().unwrap(),
            std::path::Path::new("target").canonicalize().unwrap()
        );
        let mut app = Anchor::new();
        let ctx = Context::default();
        setup(&ctx);
        ctx.style_mut(|style| style.animation_time = 0.);
        let frame = |app: &mut Anchor, events: Vec<eframe::egui::Event>| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.))),
                    events,
                    ..Default::default()
                },
                |ctx| app.manual_capture_page(ctx),
            )
        };
        let click = |app: &mut Anchor, name: &str| {
            for _ in 0..3 {
                frame(app, vec![]);
            }
            let output = frame(app, vec![]);
            let pos = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    epaint::Shape::Text(text) if text.galley.text() == name => {
                        Some(text.pos + text.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {name}"));
            let mut output = frame(app, vec![eframe::egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                output = frame(
                    app,
                    vec![
                        eframe::egui::Event::PointerMoved(pos),
                        eframe::egui::Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
            output
        };
        app.prepare_capture();
        click(&mut app, "返回首页");
        assert!(!app.capture.active());
        app.input = "需要保留的目标".into();
        app.prepare_capture();
        app.capture.draft.as_mut().unwrap().steps[0].text = "尚未保存的步骤".into();
        click(&mut app, "返回首页");
        assert!(app.capture.confirm_leave);
        click(&mut app, "继续编辑");
        assert!(
            !app.capture.confirm_leave
                && app.capture.draft.as_ref().unwrap().steps[0]
                    .text
                    .contains("尚未保存")
        );
        click(&mut app, "返回首页");
        frame(
            &mut app,
            vec![eframe::egui::Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(!app.capture.confirm_leave && app.capture.has_unsaved());
        click(&mut app, "返回首页");
        let output = click(&mut app, "放弃并返回");
        assert!(!app.capture.active());
        assert!(!output.viewport_output.values().any(|o| {
            o.commands
                .iter()
                .any(|c| matches!(c, ViewportCommand::Close))
        }));
        app.input = "窗口关闭前的草稿".into();
        app.prepare_capture();
        assert!(app.guard_window_close());
        let output = click(&mut app, "放弃并返回");
        assert!(output.viewport_output.values().any(|o| {
            o.commands
                .iter()
                .any(|c| matches!(c, ViewportCommand::Close))
        }));
        assert!(!app.guard_window_close());
        app.input = "已保存的工作".into();
        app.prepare_capture();
        let task = app.capture.draft.clone().unwrap();
        app.save_capture(task);
        assert!(!app.capture.active() && !app.guard_window_close());
    }
    #[test]
    #[ignore = "requires isolated ANCHOR_DATA_DIR and CODEX_HOME"]
    fn long_capture_keeps_save_and_back_visible_at_supported_sizes() {
        let root = std::path::PathBuf::from(std::env::var_os("ANCHOR_DATA_DIR").unwrap());
        assert!(!root.exists());
        assert_eq!(
            std::env::var_os("CODEX_HOME").map(std::path::PathBuf::from),
            Some(root.clone())
        );
        assert_eq!(
            root.parent().unwrap().canonicalize().unwrap(),
            std::path::Path::new("target").canonicalize().unwrap()
        );
        let mut app = Anchor::new();
        app.input = "长计划".into();
        app.prepare_capture();
        app.capture.draft.as_mut().unwrap().steps = (0..50)
            .map(|i| Step {
                text: format!("步骤 {i}"),
                ..Default::default()
            })
            .collect();
        let ctx = Context::default();
        setup(&ctx);
        for size in [vec2(1280., 800.), vec2(900., 616.)] {
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ctx| app.manual_capture_page(ctx),
            );
            for label in ["保存工作", "返回首页"] {
                let position = out
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        epaint::Shape::Text(text) if text.galley.text() == label => Some(text.pos),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {label}"));
                assert!(
                    position.y > size.y * 0.7 && position.y < size.y,
                    "{label}: {position:?}"
                );
            }
        }
    }
    #[test]
    fn manual_sort_preserves_steps_and_details() {
        let mut steps = ["收集资料", "核对结果", "输出报告", "人工验收"]
            .into_iter()
            .map(|text| Step {
                text: text.into(),
                detail: format!("说明 {text}"),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            steps.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(),
            ["收集资料", "核对结果", "输出报告", "人工验收"]
        );
        move_step(&mut steps, 3, 1);
        assert_eq!(
            steps.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(),
            ["收集资料", "人工验收", "核对结果", "输出报告"]
        );
        move_step(&mut steps, 99, 0);
        assert_eq!(steps.len(), 4);
        assert_eq!(steps[1].detail, "说明 人工验收");
        let original = vec![
            Step::default(),
            steps[0].clone(),
            Step::default(),
            steps[1].clone(),
        ];
        let mut revised = actual_steps(&original);
        revised.insert(
            1,
            Step {
                text: "审查插入".into(),
                ..Default::default()
            },
        );
        let merged = merge_review_steps(&original, &revised);
        assert_eq!(actual_steps(&merged), revised);
        assert_eq!(merged.iter().filter(|s| s.text.is_empty()).count(), 2);
        let mut second = actual_steps(&merged);
        second.insert(
            2,
            Step {
                text: "第二条建议".into(),
                ..Default::default()
            },
        );
        let merged_again = merge_review_steps(&merged, &second);
        assert_eq!(actual_steps(&merged_again), second);
        assert_eq!(merged_again.iter().filter(|s| s.text.is_empty()).count(), 2);
        assert!(!summary_is_stale(&actual_steps(&original), &original));
        assert!(summary_is_stale(&actual_steps(&original), &merged));
    }
    #[test]
    #[ignore = "requires a fresh ANCHOR_DATA_DIR directly under target"]
    fn manual_plan_survives_restart_with_original_and_changed_details() {
        let root = std::path::PathBuf::from(std::env::var_os("ANCHOR_DATA_DIR").unwrap());
        assert!(!root.exists());
        assert_eq!(
            root.parent().unwrap().canonicalize().unwrap(),
            std::path::Path::new("target").canonicalize().unwrap()
        );
        let mut app = Anchor::new();
        app.input = "手工目标".into();
        app.prepare_capture();
        let mut task = app.capture.draft.clone().unwrap();
        task.steps = ["核对", "交付"]
            .into_iter()
            .map(|text| Step {
                text: text.into(),
                ..Default::default()
            })
            .collect();
        task.steps[0].detail = "原始说明".into();
        app.save_capture(task);
        let id = app.selected.unwrap();
        assert_eq!(app.board.tasks[0].next, "核对");
        let mut board = app.board.clone();
        board.tasks[0].steps[0].detail = "修改后的说明".into();
        assert!(app.commit(board));
        drop(app);
        let restored = Anchor::new();
        let task = restored
            .board
            .tasks
            .iter()
            .find(|task| task.id == id)
            .unwrap();
        assert_eq!(task.steps.len(), 2);
        assert!(
            task.plan_history
                .iter()
                .any(|s| s.contains("初始方案") && s.contains("原始说明"))
        );
        assert!(
            task.plan_history
                .iter()
                .any(|s| s.contains("调整方案") && s.contains("修改后的说明"))
        );
        let note = std::fs::read_to_string(root.join("tasks").join(format!("{id}.md"))).unwrap();
        assert!(note.contains("原始说明") && note.contains("修改后的说明"));
    }
    #[test]
    #[ignore = "requires isolated data and Python"]
    fn lifecycle() {
        let dir = std::path::PathBuf::from(std::env::var_os("ANCHOR_DATA_DIR").unwrap());
        assert_eq!(
            dir.parent().unwrap().canonicalize().unwrap(),
            std::path::Path::new("target").canonicalize().unwrap()
        );
        assert!(!dir.exists());
        let mut a = Anchor::new();
        assert_eq!(a.guide, Some(0));
        a.input = "第一件工作".into();
        a.act(Action::Capture);
        let first = a.selected.unwrap();
        a.act(Action::Expand(first));
        a.act(Action::Home);
        a.input = "另一项工作".into();
        a.act(Action::Capture);
        let second = a.selected.unwrap();
        a.act(Action::Move(second, first));
        assert_eq!(a.board.tasks[0].id, second);
        let mut b = a.board.clone();
        let t = &mut b.tasks[1];
        t.context
            .push(("private-note".into(), "private-reply".into()));
        t.steps.push(Step {
            text: "核对数据".into(),
            ..Default::default()
        });
        let prompt = t.execution.start(0, first, "标题", "核对数据");
        let run = prompt
            .split("run_id=")
            .nth(1)
            .unwrap()
            .chars()
            .take(36)
            .collect::<String>();
        assert!(a.commit(b));
        let mut a = Anchor::new();
        assert!(a.guide.is_none());
        assert_eq!(a.board.tasks[1].context[1].0, "private-note");
        assert!(
            !a.board.tasks[0]
                .context
                .iter()
                .any(|v| v.0 == "private-note")
        );
        for (seq, phase) in [(1, "started"), (2, "finished")] {
            assert!(
                std::process::Command::new("python")
                    .args([
                        "-B",
                        "plugins/codex/anchor-report/scripts/report.py",
                        "--task",
                        &first.to_string(),
                        "--run-id",
                        &run,
                        "--seq",
                        &seq.to_string(),
                        "--phase",
                        phase,
                        "--summary",
                        "待核实结论",
                        "--next",
                        "请检查",
                        "--inbox",
                        dir.join("updates").to_str().unwrap()
                    ])
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
            a.route_reports(a.config.source(&dir).poll(&[]).unwrap());
            assert_eq!(a.board.tasks[0].id, second);
            assert_eq!(
                a.board.tasks[1].execution.status(),
                if seq == 1 {
                    "执行中"
                } else {
                    "待我确认"
                }
            );
            assert!(!a.board.tasks[1].steps[0].done);
            assert!(a.board.events.is_empty());
        }
        a.act(Action::Toggle(first, 0));
        assert!(!a.board.tasks[1].steps[0].done);
        assert!(!report(&a.board, true).contains("待核实结论"));
        let ctx = Context::default();
        setup(&ctx);
        let frame = |app: &mut Anchor, events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1240., 848.))),
                    events,
                    ..Default::default()
                },
                |ctx| app.desktop(ctx),
            )
        };
        frame(&mut a, vec![]);
        let view = frame(&mut a, vec![]);
        let pos = view
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                epaint::Shape::Text(t) if t.galley.text() == "确认验收" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        for pressed in [true, false] {
            frame(
                &mut a,
                vec![
                    eframe::egui::Event::PointerMoved(pos),
                    eframe::egui::Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(a.board.tasks[1].steps[0].done);
        assert!(report(&a.board, true).contains("待核实结论"));
        a.route_reports(a.config.source(&dir).poll(&[]).unwrap());
        assert_eq!(a.board.events.len(), 1);
        a.remove_work(first);
        let mut a = Anchor::new();
        a.route_reports(a.config.source(&dir).poll(&[]).unwrap());
        assert!(a.updates.is_empty());
        assert_eq!(a.board.tasks.len(), 1);
        assert_eq!(a.board.tasks[0].id, second);
        for file in ["board.json", "board.previous.json"] {
            let s = fs::read_to_string(dir.join(file)).unwrap();
            assert!(!s.contains("private-") && !s.contains(&run));
        }
    }
}
