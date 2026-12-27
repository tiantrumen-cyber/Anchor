//! Home actions and application routing. Keep transient UI separate from user records.
use super::*;
use crate::dialogs::{primary, quiet, secondary};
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
fn delegate(t: &Task) -> bool {
    t.execution.step().is_none()
        && t.steps
            .iter()
            .find(|s| !s.done)
            .is_some_and(|s| s.detail.starts_with("可交给 AI"))
}
fn advice(b: &Board) -> String {
    let unfinished = || b.tasks.iter().filter(|t| !t.done);
    if let Some(t) = unfinished().find(|t| t.execution.review().is_some()) {
        return format!("「{}」已有交付，先核对结果，再决定是否记入成果。", t.title);
    }
    let ai = unfinished().find(|t| delegate(t));
    let human = unfinished().find(|t| {
        !delegate(t)
            && t.execution.step().is_none()
            && !["等待", "排查中", "阻塞"]
                .iter()
                .any(|s| t.status.contains(s))
    });
    match (ai, human) {
        (Some(t), other) => {
            let mut s = format!("先让 AI {}。", first_action(t).trim_end_matches('。'));
            if !t.report_at.is_empty() {
                s.push_str(t.report_at.trim_end_matches('。'));
                s.push('。');
            }
            if let Some(x) = other {
                s.push_str(&format!("你可以继续「{}」。", x.title));
            }
            s
        }
        (None, Some(t)) if !t.report_at.is_empty() => {
            format!("先推进「{}」。{}", t.title, t.report_at)
        }
        (None, Some(t)) if !first_action(t).is_empty() => format!(
            "先推进「{}」，从{}开始。",
            t.title,
            first_action(t).trim_end_matches('。')
        ),
        (None, Some(t)) => format!("先为「{}」定一个可以验证的步骤。", t.title),
        _ if unfinished().next().is_some() => {
            "先核对等待条件和执行回报，暂时不用增加并行工作。".into()
        }
        _ => String::new(),
    }
}
impl Anchor {
    pub(crate) fn forget_view(&mut self) {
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
            .frame(
                Frame::NONE
                    .fill(Color32::WHITE)
                    .inner_margin(Margin::symmetric(100, 48)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    if quiet(ui, "返回修改") {
                        self.capture = Default::default();
                        return;
                    }
                    ui.add_space(32.);
                    ui.heading("先推进一个阶段");
                    ui.add_space(14.);
                    ui.label(&self.capture.raw);
                    ui.add_space(20.);
                    ui.separator();
                    ui.add_space(14.);
                    if let Some(t) = self.capture.draft.clone() {
                        ui.heading(&t.title);
                        if !t.why.is_empty() {
                            ui.label(&t.why);
                        }
                        for (i, s) in t.steps.iter().enumerate() {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(format!("{}    {}", i + 1, s.text));
                                if s.detail.starts_with("可交给 AI") {
                                    ui.colored_label(Color32::from_rgb(8, 119, 111), "可交给 AI");
                                }
                            });
                        }
                        if !t.report_at.is_empty() {
                            ui.add_space(16.);
                            ui.label(format!("可汇报节点    {}", t.report_at));
                        }
                        ui.add_space(20.);
                        if primary(ui, "采用并加入工作台") {
                            self.save_capture(t);
                            return;
                        }
                    } else if self.capture.pending.is_some() {
                        ui.spinner();
                        ui.label("正在梳理步骤、可交给 AI 的部分和汇报节点…");
                    } else {
                        ui.colored_label(Color32::from_rgb(156, 64, 35), &self.capture.error);
                        if secondary(ui, "重试") {
                            self.begin_capture();
                        }
                    }
                    if quiet(ui, "只记录原话") {
                        self.keep_raw();
                    }
                });
            });
    }
    pub(crate) fn desktop(&mut self, ctx: &Context) {
        if !self.error.is_empty()
            || (self.panel.is_none()
                && (!self.notice.is_empty()
                    || !self.updates.is_empty() && self.open_work.is_none()))
        {
            TopBottomPanel::bottom("feedback").show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if !self.error.is_empty() {
                        ui.colored_label(Color32::from_rgb(167, 66, 50), &self.error);
                        if quiet(ui, "知道了") {
                            self.error.clear();
                        }
                    } else if !self.notice.is_empty() {
                        ui.label(&self.notice);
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
            let statuses: HashMap<_, _> = self
                .board
                .tasks
                .iter()
                .filter_map(|t| {
                    let status = t.execution.status();
                    if !status.is_empty() {
                        Some((t.id, status.to_string()))
                    } else if delegate(t) {
                        Some((t.id, "可交给 AI".into()))
                    } else {
                        None
                    }
                })
                .collect();
            let mut tip = advice(&self.board);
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
            ) {
                self.act(a);
            } else if self.selected.is_some()
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
            {
                self.selected = None;
            }
        }
        if let Some(id) = deletion {
            let r = Modal::new(Id::new("delete_work")).show(ctx, |ui| {
                ui.set_width(404.);
                ui.heading("删除这项工作？");
                if let Some(t) = self.board.tasks.iter().find(|t| t.id == id) {
                    ui.label(&t.title);
                }
                ui.label("同时清除本地对话、步骤和执行关联。已确认的汇报记录和外部文件会保留。");
                ui.horizontal(|ui| {
                    if secondary(ui, "取消") {
                        self.panel = None;
                    }
                    if ui
                        .add_sized(
                            [105., 40.],
                            Button::new(RichText::new("确认删除").color(Color32::WHITE))
                                .fill(Color32::from_rgb(163, 54, 34)),
                        )
                        .clicked()
                    {
                        self.remove_work(id);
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
