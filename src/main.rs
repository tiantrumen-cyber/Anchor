#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod credentials;
mod desk;
mod dialogs;
mod discussion;
mod dsh;
mod execution;
mod herdr;
mod integrations;
mod link;
mod model;
mod opportunities;
mod opportunity_scan;
mod planner;
mod preferences;
mod providers;
mod relay;
mod remote;
#[cfg(test)]
mod remote_tests;
mod remote_ui;
mod review;
mod services;
mod storage;
mod task_notes;
mod theme;
mod ui;
mod work;
use eframe::egui::*;
use model::*;
use services::*;
use std::{
    fs,
    sync::mpsc,
    time::{Duration, Instant},
};
use storage::Store;
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Scan,
    Handoff(u64, Option<usize>),
    Connect,
    Select(u64),
    Expand(u64),
    Toggle(u64, usize),
    Move(u64, u64),
    Capture,
    Prepare,
    Skip,
    Delete(u64),
    Guide,
    Discuss,
    Focus,
    Home,
    Plan,
    FinishDay,
    Prompt,
    Finish,
    Step(usize),
    Edit(u64),
    New,
    Inbox,
    Activity,
    Done,
    Project(String),
    Study,
    Report,
    Settings,
    Submit,
    Clear,
    Import,
}
enum SettingsLeave {
    Return,
    Action(Action),
    Window,
}
struct Anchor {
    opportunities: opportunities::Discovery,
    selected: Option<u64>,
    open_work: Option<u64>,
    work: work::Workspace,
    capture: desk::Capture,
    playbooks: preferences::Editor,
    discussion: discussion::Discussion,
    guide: Option<usize>,
    tab: usize,
    followups: bool,
    connection: providers::Connection,
    settings_leave: Option<SettingsLeave>,
    bridge: integrations::Bridge,
    herdr: herdr::HerdrState,
    remote: remote_ui::Connections,
    board: Board,
    store: Store,
    config: Config,
    focus: bool,
    input: String,
    panel: Option<Action>,
    draft: Task,
    buffer: String,
    memory: String,
    vault: String,
    settings: Config,
    notice: String,
    last_poll: Instant,
    updates: Vec<Update>,
    question: String,
    history: String,
    answer: String,
    pending: Option<mpsc::Receiver<Result<String, String>>>,
    error: String,
}
impl Anchor {
    fn new() -> Self {
        let store = Store::new();
        let mut error = String::new();
        let mut board = match store.load() {
            Ok(Some(b)) => b,
            Ok(None) => {
                let b = Board::default();
                if let Err(e) = store.save(&b) {
                    error = e
                };
                b
            }
            Err(e) => {
                error = e;
                Board::default()
            }
        };
        normalize(&mut board);
        if error.is_empty()
            && let Err(e) = task_notes::sync(store.root(), &Board::default(), &board, false)
        {
            error = e;
        }
        let mut config: Config = fs::read(store.root().join("settings.json"))
            .ok()
            .and_then(|x| serde_json::from_slice(&x).ok())
            .unwrap_or_default();
        config.timeline.register(&board);
        if !store.root().join("settings.json").exists() && error.is_empty() {
            if let Err(e) = fs::write(
                store.root().join("settings.json"),
                serde_json::to_vec_pretty(&config).unwrap(),
            ) {
                error = e.to_string();
            }
        }
        let _ = fs::create_dir_all(store.root().join("updates"));
        Self {
            opportunities: Default::default(),
            selected: None,
            open_work: None,
            work: Default::default(),
            capture: Default::default(),
            playbooks: Default::default(),
            guide: (!config.guide_done && board == Board::default() && error.is_empty())
                .then_some(0),
            discussion: Default::default(),
            board,
            tab: 0,
            followups: true,
            connection: Default::default(),
            settings_leave: None,
            bridge: Default::default(),
            herdr: Default::default(),
            remote: Default::default(),
            store,
            config,
            focus: false,
            input: String::new(),
            panel: None,
            draft: Task::default(),
            buffer: String::new(),
            memory: String::new(),
            vault: String::new(),
            settings: Config::default(),
            notice: String::new(),
            last_poll: Instant::now() - Duration::from_secs(60),
            updates: vec![],
            question: String::new(),
            history: String::new(),
            answer: String::new(),
            pending: None,
            error,
        }
    }
    #[cfg(test)]
    fn new_demo() -> Self {
        let mut a = Self::new();
        if a.board.tasks.is_empty() {
            a.commit(Board::seed());
        }
        a.guide = None;
        a
    }
    fn finish_guide(&mut self) {
        self.guide = None;
        let mut c = self.config.clone();
        c.guide_done = true;
        self.save_config(c);
    }
    fn publish_markdown(&mut self) {
        if let Err(e) = storage::export(&self.board) {
            self.error = format!("本地已保存，Markdown 同步暂停。{e}");
            let mut c = self.config.clone();
            c.sync_markdown = false;
            self.save_config(c);
        }
    }
    fn commit(&mut self, mut b: Board) -> bool {
        normalize(&mut b);
        if matches!(self.panel, Some(Action::Import)) {
            let stamp = chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default();
            for (i, task) in b.tasks.iter_mut().enumerate() {
                task.notebook_scope = format!("import-{stamp}-{i}");
            }
        }
        if !matches!(self.panel, Some(Action::Import | Action::Clear)) {
            for task in &mut b.tasks {
                if let Some(old) = self.board.tasks.iter().find(|old| old.id == task.id) {
                    let plan = |t: &Task| {
                        t.steps
                            .iter()
                            .map(|s| (s.text.clone(), s.detail.clone(), s.delegate))
                            .collect::<Vec<_>>()
                    };
                    if plan(old) != plan(task) {
                        if !task
                            .plan_history
                            .iter()
                            .any(|entry| entry.starts_with("初始方案\n"))
                        {
                            task.plan_history
                                .insert(0, format!("初始方案\n{}", old.plan_snapshot()));
                        }
                        task.plan_history.push(format!(
                            "调整方案 · {}\n{}",
                            chrono::Local::now().format("%Y-%m-%d %H:%M"),
                            task.plan_snapshot()
                        ));
                    }
                }
            }
        }
        match self.store.save(&b) {
            Ok(()) => {
                let mut c = self.config.clone();
                if matches!(self.panel, Some(Action::Import | Action::Clear)) {
                    self.forget_view();
                    c.timeline = Default::default();
                }
                c.timeline.register(&b);
                for t in &b.tasks {
                    if self.board.tasks.iter().any(|old| {
                        old.id == t.id
                            && (old.done != t.done
                                || old.status != t.status
                                || old.steps != t.steps
                                || old.next != t.next)
                    }) {
                        c.timeline.advanced(t.id);
                    }
                }
                if let Err(e) = task_notes::sync(
                    self.store.root(),
                    &self.board,
                    &b,
                    matches!(self.panel, Some(Action::Import)),
                ) {
                    self.error = e;
                }
                self.board = b;
                self.save_config(c);
                if self.config.sync_markdown
                    && !matches!(
                        self.panel,
                        Some(Action::Settings | Action::Clear | Action::Import)
                    )
                {
                    self.publish_markdown();
                }
                self.panel = None;
                self.focus &= active(&self.board).is_some();
                self.notice.clear();
                true
            }
            Err(e) => {
                self.error = e;
                false
            }
        }
    }
    fn save_config(&mut self, c: Config) -> bool {
        let path = self.store.root().join("settings.json");
        let tmp = path.with_extension("tmp");
        if let Err(e) = fs::write(&tmp, serde_json::to_vec_pretty(&c).unwrap())
            .and_then(|_| fs::rename(&tmp, &path))
        {
            self.error = e.to_string();
            return false;
        }
        if self.config.endpoint != c.endpoint
            || self.config.model != c.model
            || self.config.protocol != c.protocol
        {
            self.opportunities = Default::default();
            self.discussion = Default::default();
            self.pending = None;
            self.capture = Default::default();
            self.work = Default::default();
            self.history.clear();
            self.answer.clear();
        }
        self.config = c;
        self.last_poll = Instant::now() - Duration::from_secs(60);
        true
    }
    fn settings_dirty(&self) -> bool {
        self.memory != self.board.memory
            || self.vault != self.board.vault
            || self.settings.endpoint != self.config.endpoint
            || self.settings.model != self.config.model
            || self.settings.protocol != self.config.protocol
            || self.settings.provider != self.config.provider
            || self.settings.inbox != self.config.inbox
            || self.settings.sync_markdown != self.config.sync_markdown
            || self.connection.has_unsaved()
            || self.playbooks.has_unsaved()
            || self.remote.has_unsaved_alias()
    }
    fn discard_settings(&mut self) {
        self.settings = self.config.clone();
        self.memory = self.board.memory.clone();
        self.vault = self.board.vault.clone();
        self.connection = Default::default();
        self.playbooks = Default::default();
        self.remote.discard_alias();
    }
    fn guard_window_close(&mut self) -> bool {
        if self.panel == Some(Action::Settings) && self.settings_dirty() {
            self.settings_leave = Some(SettingsLeave::Window);
            true
        } else if self.capture.active() && self.capture.has_unsaved() {
            self.capture.request_window_close();
            true
        } else {
            false
        }
    }
    fn act(&mut self, a: Action) {
        if self.panel == Some(Action::Settings) && self.settings_dirty() {
            self.settings_leave = Some(SettingsLeave::Action(a));
            return;
        }
        self.tab = 0;
        self.notice.clear();
        let cur = active(&self.board).cloned().unwrap_or_default();
        match &a {
            Action::Scan | Action::Handoff(..) => return, // Handled with the home view's clipboard context.
            Action::Guide => {
                self.panel = None;
                self.selected = None;
                self.open_work = None;
                self.guide = Some(0);
                return;
            }
            Action::Connect => {
                self.act(Action::Settings);
                self.tab = 1;
                return;
            }
            Action::Prepare => {
                self.prepare_capture();
                return;
            }
            Action::Capture => {
                self.begin_capture();
                return;
            }
            Action::Select(id) => {
                self.selected = if self.selected == Some(*id) || *id == 0 {
                    None
                } else {
                    Some(*id)
                };
                return;
            }
            Action::Expand(id) => {
                if self.board.tasks.iter().any(|t| t.id == *id) {
                    if self.guide.is_some() {
                        self.finish_guide();
                    }
                    self.panel = None;
                    self.open_work = Some(*id);
                    self.work = Default::default();
                }
                return;
            }
            Action::Move(from, to) => {
                self.move_work(*from, *to);
                return;
            }
            Action::Toggle(id, i) => {
                self.toggle_step(*id, *i);
                return;
            }
            Action::Skip => {
                self.finish_guide();
                return;
            }
            Action::Home => {
                self.work = Default::default();
                self.open_work = None;
                self.focus = false;
                self.panel = None;
                return;
            }
            Action::Focus => {
                self.focus = cur.id != 0;
                return;
            }
            Action::Step(i) => {
                let mut b = self.board.clone();
                if let Some(t) = b.tasks.iter_mut().find(|t| t.id == cur.id) {
                    if let Some(s) = t.steps.get_mut(*i) {
                        s.done = !s.done;
                        self.commit(b);
                    }
                }
                return;
            }
            Action::Edit(id) => {
                if let Some(t) = self.board.tasks.iter().find(|t| t.id == *id) {
                    self.draft = t.clone()
                } else {
                    return;
                }
            }
            Action::New => {
                self.draft = Task {
                    project: "收件箱".into(),
                    today: cur.id == 0,
                    status: "待安排".into(),
                    ..Default::default()
                };
            }
            Action::Prompt => self.buffer = prompt(&cur),
            Action::Report | Action::FinishDay => {
                self.buffer = report(&self.board, a == Action::Report);
                if a == Action::FinishDay {
                    self.buffer.push_str("\n## 下次继续\n");
                    self.buffer.push_str(
                        &self
                            .config
                            .timeline
                            .recommendation(&self.board)
                            .and_then(|id| self.board.tasks.iter().find(|t| t.id == id))
                            .map_or_else(
                                || "检查等待中的依赖，按最新进展安排。".into(),
                                |t| format!("{} · {}", t.title, t.next),
                            ),
                    );
                }
            }
            Action::Finish => {
                self.followups = true;
                self.buffer = cur.title.clone();
            }
            Action::Settings => {
                self.connection = Default::default();
                self.settings = self.config.clone();
                self.vault = self.board.vault.clone();
                self.memory = self.board.memory.clone();
            }
            Action::Submit => {
                if !self.input.trim().is_empty() {
                    self.bridge = Default::default();
                    self.pending = None;
                    self.question = std::mem::take(&mut self.input);
                    self.answer.clear();
                    self.history.clear()
                }
                self.buffer = self.question.clone();
            }
            Action::Activity => self.last_poll = Instant::now() - Duration::from_secs(60),
            _ => {}
        }
        self.panel = Some(a);
    }
    fn ask(&mut self, ctx: &Context) {
        if self.pending.is_some() {
            return;
        }
        if self.config.endpoint.is_empty() {
            self.answer = LocalAdvisor
                .suggest(&self.board, &self.question)
                .unwrap_or_default();
            return;
        }
        let advisor = ChatAdvisor::new(&self.config, "");
        let b = self.board.clone();
        let q = if self.history.is_empty() {
            self.question.clone()
        } else {
            format!("{}\n继续讨论：{}", self.history, self.question)
        };
        self.history = q.clone();
        let (ctx, (tx, rx)) = (ctx.clone(), mpsc::channel());
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(advisor.suggest(&b, &q));
            ctx.request_repaint();
        });
    }
}
impl eframe::App for Anchor {
    #[cfg(feature = "qa")]
    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        if std::env::var_os("ANCHOR_QA").is_none() {
            return;
        }
        let file = self.store.root().join("replay");
        ctx.request_repaint_after(Duration::from_millis(65));
        let Ok(cmd) = fs::read_to_string(&file) else {
            return;
        };
        let _ = fs::remove_file(file);
        let mut parts = cmd.split_whitespace();
        let Some(key) = parts.next() else { return };
        if key == "wheel" {
            if let Some(delta) = parts.next().and_then(|s| s.parse::<f32>().ok()) {
                input.focused = true;
                input.events.push(eframe::egui::Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(0., delta),
                    modifiers: Modifiers::NONE,
                });
            }
            return;
        }
        if let Some((w, h)) = match key {
            "compact-size" => Some((900., 616.)),
            "wide-size" => Some((1280., 800.)),
            "default-size" => Some((1160., 794.)),
            _ => None,
        } {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(w, h) / ctx.zoom_factor()));
            return;
        }
        if let Ok(x) = key.parse::<f32>() {
            let y = parts.next().unwrap().parse().unwrap();
            let pos = pos2(x, y);
            input.focused = true;
            input.events.push(eframe::egui::Event::PointerMoved(pos));
            if let Some(phase) = parts.next() {
                input.events.push(eframe::egui::Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: phase == "down",
                    modifiers: Modifiers::NONE,
                });
            }
        } else {
            self.panel = None;
            let a = match key {
                "demo" => {
                    self.finish_guide();
                    if self.board == Board::default() {
                        let mut b = Board::seed();
                        b.tasks[0].steps[0].detail = "可交给 AI · 汇总原始表格，标记缺项".into();
                        b.tasks[3].steps = vec![
                            Step {
                                text: "确认环境权限".into(),
                                ..Default::default()
                            },
                            Step {
                                text: "调研接口验证方法".into(),
                                ..Default::default()
                            },
                        ];
                        b.tasks[4].steps = vec![Step {
                            text: "拟定浏览器兼容性测试清单".into(),
                            ..Default::default()
                        }];
                        b.tasks[0].report_at = "整理完首轮数据即可汇报初步结果。".into();
                        self.commit(b);
                    }
                    return;
                }
                "long-advice" => {
                    self.finish_guide();
                    let mut b = Board::seed();
                    b.tasks[0].report_at = (0..60)
                        .map(|i| format!("第{i}行：这是一段需要完整显示的中文建议。\n"))
                        .collect();
                    self.commit(b);
                    return;
                }
                "empty" => {
                    self.finish_guide();
                    return;
                }
                "sidebar" => Action::Select(1),
                "work" => Action::Expand(1),
                "review-demo" => {
                    self.finish_guide();
                    let mut b = Board::seed();
                    b.tasks[0].steps = vec![
                        Step {
                            text: "整理首轮响应时间测试结果并核对版本线索表".into(),
                            detail: "保留证据来源、未覆盖范围和待确认项。".into(),
                            ..Default::default()
                        },
                        Step {
                            text: "输出交付摘要并等待用户验收".into(),
                            ..Default::default()
                        },
                    ];
                    self.commit(b);
                    let task = self.board.tasks[0].clone();
                    self.act(Action::Expand(task.id));
                    self.work.review_sample(
                        &task,
                        &self.config,
                        self.store.root(),
                        &self.board.memory,
                    );
                    return;
                }
                "delete" => Action::Delete(1),
                "toggle" => Action::Toggle(1, 0),
                "move" => Action::Move(1, 2),
                "discuss" => Action::Discuss,
                "plan" => Action::Plan,
                "edit" => Action::Edit(1),
                "new" => Action::New,
                "settings" | "remote" | "providers" | "preferences" | "data" => Action::Settings,
                "activity" | "herdr" => Action::Activity,
                "capture" | "failure" => {
                    self.act(Action::Home);
                    self.sample_capture(key == "failure");
                    return;
                }
                "skill" => Action::Activity,
                "report" => Action::Report,
                "end" => Action::FinishDay,
                "inbox" => Action::Inbox,
                "project" => Action::Project("演示应用".into()),
                "summary" => Action::Done,
                "ask" => Action::Submit,
                "prompt" => Action::Prompt,
                "finish" => Action::Finish,
                "clear" => Action::Clear,
                "import" => Action::Import,
                "study" => Action::Study,
                _ => Action::Home,
            };
            self.act(a);
            if matches!(key, "settings" | "providers") {
                providers::select(&mut self.settings, 1);
                self.tab = 1;
            }
            if key == "providers" {
                self.connection.preview_options();
            }
            if key == "herdr" || key == "data" {
                self.tab = 2;
            }
            if key == "remote" {
                self.tab = 3;
            }
            if key == "skill" {
                self.tab = 1;
            }
        }
    }

    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && self.guard_window_close() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        let sz = ctx.screen_rect().size() * ctx.zoom_factor();
        let scale = (sz.x / 1240.).min(sz.y / 848.).clamp(0.65, 1.4);
        if (scale - ctx.zoom_factor()).abs() > 0.002 {
            ctx.set_zoom_factor(scale)
        }

        if self.last_poll.elapsed() > Duration::from_secs(5) {
            self.last_poll = Instant::now();
            match self
                .config
                .source(self.store.root())
                .poll(&self.config.reviewed)
            {
                Ok(u) => self.route_reports(u),
                Err(e) => self.notice = e,
            }
        }
        self.pump_remote(ctx);
        ctx.request_repaint_after(Duration::from_secs(5));
        #[cfg(feature = "qa")]
        if std::env::var_os("ANCHOR_QA").is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        if let Some(rx) = &self.pending {
            if let Ok(res) = rx.try_recv() {
                if let Ok(s) = &res {
                    self.history.push_str(&format!("\n上次建议：{s}"));
                }
                self.answer = res.unwrap_or_else(|s| s);
                self.pending = None
            }
        }
        self.desktop(ctx);
        #[cfg(feature = "qa")]
        if std::env::var_os("ANCHOR_QA").is_some() {
            // Replay exercises the real copy button without changing the desktop clipboard.
            ctx.output_mut(|o| {
                o.commands
                    .retain(|cmd| !matches!(cmd, OutputCommand::CopyText(_)))
            });
            let root = self.store.root();
            if root.join("capture-frame").exists() {
                if let Some(im) = ctx.input(|i| {
                    i.events.iter().find_map(|event| match event {
                        eframe::egui::Event::Screenshot { image, .. } => Some(image.clone()),
                        _ => None,
                    })
                }) {
                    let icon = IconData {
                        width: im.width() as u32,
                        height: im.height() as u32,
                        rgba: im.pixels.iter().flat_map(|c| c.to_array()).collect(),
                    };
                    if image::save_buffer(
                        root.join("frame.png"),
                        &icon.rgba,
                        icon.width,
                        icon.height,
                        image::ColorType::Rgba8,
                    )
                    .is_ok()
                    {
                        let _ = fs::remove_file(root.join("capture-frame"));
                    }
                } else {
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
                }
            }
        }
    }
}
fn setup(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    for (name, paths) in [
        (
            "regular",
            [
                "C:/Windows/Fonts/msyh.ttc",
                "/System/Library/Fonts/PingFang.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            ],
        ),
        (
            "strong",
            [
                "C:/Windows/Fonts/msyhbd.ttc",
                "/System/Library/Fonts/PingFang.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",
            ],
        ),
    ] {
        if let Some(bytes) = paths.iter().find_map(|p| fs::read(p).ok()) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
            if name == "regular" {
                for family in [FontFamily::Proportional, FontFamily::Monospace] {
                    fonts
                        .families
                        .get_mut(&family)
                        .unwrap()
                        .insert(0, name.into())
                }
            }
        }
    }
    let mut bold = fonts.families[&FontFamily::Proportional].clone();
    if fonts.font_data.contains_key("strong") {
        bold.insert(0, "strong".into())
    }
    fonts.families.insert(FontFamily::Name("Bold".into()), bold);
    theme::install(ctx, fonts);
}
fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap();
    let viewport = ViewportBuilder::default()
        .with_title("Anchor · 今日工作台")
        .with_inner_size([1160., 794.])
        .with_min_inner_size([900., 616.])
        .with_icon(icon);
    eframe::run_native(
        "Anchor",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(|cc| {
            setup(&cc.egui_ctx);
            Ok(Box::new(Anchor::new()))
        }),
    )
}
