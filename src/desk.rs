//! Home actions and application routing. Keep transient UI separate from user records.
use super::*;
use crate::dialogs::{primary, quiet, secondary};
use crate::theme::{BLUE, INK, LINE, MUTED, PALE, RUST, TEAL, WHITE};
use std::collections::HashMap;
#[derive(Default)]
pub(crate) struct Capture {
    raw: String,
    pending: Option<mpsc::Receiver<Result<Task, String>>>,
    draft: Option<Task>,
    error: String,
}

fn first_action(t: &Task) -> &str {
    t.steps
        .iter()
        .find(|s| !s.done)
        .map(|s| s.text.as_str())
        .unwrap_or(&t.next)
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
                Ok(()) => self.board = b,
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
        if !self.capture.raw.is_empty() {
            t.context
                .push((self.capture.raw.clone(), "已记录工作要求".into()));
        }
        let id = t.id;
        b.tasks.push(t);
        if self.commit(b) {
            self.selected = Some(id);
            self.capture = Default::default();
            self.input.clear();
        }
    }
    pub(crate) fn begin_capture(&mut self) {
        let raw = self.input.trim().to_owned();
        if raw.is_empty() {
            self.notice = "写下一件想推进的工作".into();
            return;
        }
        self.capture = Capture {
            raw: raw.clone(),
            ..Default::default()
        };
        if self.config.endpoint.is_empty() {
            self.keep_raw();
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.capture.pending = Some(rx);
        let config = self.config.clone();
        let b = Board {
            memory: self.board.memory.clone(),
            ..Default::default()
        };
        std::thread::spawn(move || {
            let result = integrations::decompose(&ChatAdvisor::new(&config, ""), &b, &raw);
            let _ = tx.send(result);
        });
    }
    fn keep_raw(&mut self) {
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
    #[cfg(feature = "qa")]
    pub(crate) fn sample_capture(&mut self, failure: bool) {
        self.capture = Capture {
            raw: "整理首轮响应时间测试结果，例会前给出一页摘要。".into(),
            draft: if failure {
                None
            } else {
                self.board.tasks.first().cloned()
            },
            error: if failure {
                "连接超时，请检查网络或模型服务后重试。".into()
            } else {
                String::new()
            },
            ..Default::default()
        };
    }
    fn capture_page(&mut self, ctx: &Context) {
        if let Some(rx) = &self.capture.pending {
            ctx.request_repaint_after(Duration::from_millis(100));
            let result = match rx.try_recv() {
                Ok(x) => Some(x),
                Err(mpsc::TryRecvError::Disconnected) => Some(Err("请求中断".into())),
                _ => None,
            };
            if let Some(r) = result {
                self.capture.pending = None;
                match r {
                    Ok(t) => self.capture.draft = Some(t),
                    Err(e) => self.capture.error = e,
                }
            }
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(WHITE))
            .show(ctx, |ui| {
                let outer = ui.available_rect_before_wrap().shrink2(vec2(24., 32.));
                let bounds = Rect::from_center_size(
                    outer.center(),
                    vec2(outer.width().min(880.), outer.height()),
                );
                ui.scope_builder(UiBuilder::new().max_rect(bounds), |ui| {
                    ScrollArea::vertical().show(ui, |ui| {
                        ui.set_width(ui.available_width() - 12.);
                        let title = |text: &str, size: f32| {
                            RichText::new(text)
                                .font(FontId::new(size, FontFamily::Name("Bold".into())))
                                .color(INK)
                        };
                        ui.horizontal(|ui| {
                            ui.label(title("先推进一个阶段", 28.));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if quiet(ui, "返回修改") {
                                    self.capture = Default::default();
                                }
                            });
                        });
                        if self.capture.raw.is_empty() {
                            return;
                        }
                        ui.add_space(14.);
                        Frame::NONE
                            .fill(PALE)
                            .inner_margin(18)
                            .corner_radius(10)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new("工作要求").size(14.).color(MUTED));
                                ui.label(&self.capture.raw);
                            });
                        ui.add_space(18.);
                        if let Some(t) = self.capture.draft.clone() {
                            ui.label(title(&t.title, 22.));
                            if !t.why.is_empty() {
                                ui.label(RichText::new(&t.why).color(MUTED));
                            }
                            ui.add_space(8.);
                            for (i, s) in t.steps.iter().enumerate() {
                                ui.separator();
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!("{:02}", i + 1))
                                            .color(MUTED)
                                            .size(14.),
                                    );
                                    ui.label(title(&s.text, 16.));
                                    if opportunities::local(&t, Some(i)).is_some() {
                                        ui.label(RichText::new("可交给 AI").color(TEAL).size(14.));
                                    }
                                });
                            }
                            if !t.report_at.is_empty() {
                                ui.add_space(12.);
                                ui.label(title("汇报节点", 16.).color(TEAL));
                                ui.label(&t.report_at);
                            }
                        } else if self.capture.pending.is_some() {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.colored_label(BLUE, "正在梳理步骤、可交给 AI 的部分和汇报节点…");
                            });
                        } else {
                            ui.label(title("暂时无法拆解", 18.).color(RUST));
                            ui.colored_label(RUST, &self.capture.error);
                        }
                        ui.add_space(22.);
                        ui.horizontal_wrapped(|ui| {
                            if let Some(t) = self.capture.draft.clone() {
                                if primary(ui, "采用并加入工作台") {
                                    self.save_capture(t);
                                    return;
                                }
                            } else if self.capture.pending.is_none() && secondary(ui, "重试") {
                                self.begin_capture();
                            }
                            if quiet(ui, "只记录原话") {
                                self.keep_raw();
                            }
                        });
                    });
                });
            });
    }
    pub(crate) fn desktop(&mut self, ctx: &Context) {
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
        } else if !self.capture.raw.is_empty() {
            self.capture_page(ctx);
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
                tip =
                    "写下或粘贴工作要求。添加时会将原话和工作偏好发给已配置的模型，确认后再保存。"
                        .into();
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
                        "将同时删除本地对话、步骤和执行关联。已确认的汇报记录和外部文件会保留。",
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
    #[ignore = "MiMo live test for home capture with synthetic work"]
    fn live_home_capture() {
        let dir = std::path::PathBuf::from(std::env::var_os("ANCHOR_DATA_DIR").unwrap());
        assert_eq!(
            dir.parent().unwrap().canonicalize().unwrap(),
            std::path::Path::new("target").canonicalize().unwrap()
        );
        assert!(!dir.exists());
        let mut app = Anchor::new();
        assert_eq!(app.board, Board::default());
        providers::select(&mut app.config, 1);
        assert_eq!(
            app.config.endpoint,
            "https://token-plan-cn.xiaomimimo.com/v1/chat/completions"
        );
        app.input = "虚构练习：下周三之前整理一页会议纪要，列出待确认事项，先准备一版草稿。".into();
        app.act(Action::Capture);
        let ctx = Context::default();
        setup(&ctx);
        let start = Instant::now();
        while app.capture.pending.is_some() && start.elapsed() < Duration::from_secs(130) {
            let _ = ctx.run(RawInput::default(), |ctx| app.desktop(ctx));
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(app.capture.error.is_empty(), "{}", app.capture.error);
        let draft = app.capture.draft.clone().expect("no draft");
        assert!(!draft.steps.is_empty() && !draft.report_at.is_empty());
        assert!(app.board.tasks.is_empty());
        app.save_capture(draft);
        assert_eq!(Anchor::new().board.tasks.len(), 1);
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
