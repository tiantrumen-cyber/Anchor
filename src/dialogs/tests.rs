//! Run with ANCHOR_DATA_DIR pointing at a new, empty directory under target/.
use super::*;
use std::cell::RefCell;

thread_local! {
    static TARGET: RefCell<(String,Option<Rect>)> = RefCell::default();
}

pub(super) fn track(text: &str, r: &Response) {
    TARGET.with_borrow_mut(|(name, rect)| {
        if text == name && rect.is_none() {
            *rect = Some(r.rect);
            r.scroll_to_me_animation(Some(Align::Center), style::ScrollAnimation::none());
        }
    })
}

struct Driver {
    ctx: Context,
    app: Anchor,
    close_requested: bool,
}
impl Driver {
    fn frame(&mut self, events: Vec<eframe::egui::Event>) {
        TARGET.with_borrow_mut(|x| x.1 = None);
        let output = self.ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1240., 848.))),
                events,
                ..Default::default()
            },
            |ctx| self.app.dialog(ctx),
        );
        self.close_requested |= output.viewport_output.values().any(|o| {
            o.commands
                .iter()
                .any(|cmd| matches!(cmd, ViewportCommand::Close))
        });
        assert!(self.app.error.is_empty(), "{}", self.app.error);
    }
    fn click(&mut self, name: &str) {
        TARGET.with_borrow_mut(|x| x.0 = name.into());
        for _ in 0..5 {
            self.frame(vec![]);
        }
        let pos = TARGET.with_borrow(|x| {
            x.1.unwrap_or_else(|| panic!("missing {name} in {:?}", self.app.panel))
                .center()
        });
        for pressed in [true, false] {
            self.frame(vec![
                eframe::egui::Event::PointerMoved(pos),
                eframe::egui::Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
    }
}
#[test]
#[ignore = "requires an isolated ANCHOR_DATA_DIR and CODEX_HOME"]
fn settings_navigation_preserves_or_explicitly_discards_edits() {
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
    let ctx = Context::default();
    setup(&ctx);
    let mut d = Driver {
        ctx,
        app: Anchor::new(),
        close_requested: false,
    };
    d.app.act(Action::Settings);
    d.click("返回工作台");
    assert!(d.app.panel.is_none());
    d.app.act(Action::Settings);
    d.app.settings.reviewed.push("后台字段".into());
    d.app.settings.servers.push("后台连接".into());
    assert!(!d.app.settings_dirty());
    d.app.memory = "未保存的工作习惯".into();
    d.click("数据管理");
    d.click("工作偏好");
    assert_eq!(d.app.memory, "未保存的工作习惯");
    d.click("返回工作台");
    assert!(matches!(d.app.settings_leave, Some(SettingsLeave::Return)));
    d.click("继续编辑");
    assert!(d.app.settings_leave.is_none() && d.app.settings_dirty());
    let escape = || eframe::egui::Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    d.frame(vec![escape()]);
    assert!(matches!(d.app.settings_leave, Some(SettingsLeave::Return)));
    d.frame(vec![escape()]);
    assert!(d.app.settings_leave.is_none());
    assert_eq!(d.app.memory, "未保存的工作习惯");
    d.click("返回工作台");
    d.click("放弃更改");
    assert!(d.app.panel.is_none() && !d.app.settings_dirty());
    d.app.act(Action::Settings);
    d.app.settings.model = "待保存的模型".into();
    assert!(d.app.guard_window_close());
    d.click("继续编辑");
    assert!(d.app.settings_dirty() && !d.close_requested);
    assert!(d.app.guard_window_close());
    d.click("放弃更改");
    assert!(d.close_requested && !d.app.guard_window_close());
}
#[test]
#[ignore = "requires an isolated ANCHOR_DATA_DIR"]
fn workflows() {
    let path = std::path::PathBuf::from(std::env::var_os("ANCHOR_DATA_DIR").unwrap());
    assert!(path.is_absolute());
    assert_eq!(
        path.parent().unwrap().canonicalize().unwrap(),
        std::path::Path::new("target").canonicalize().unwrap()
    );
    assert!(!path.exists());
    assert_eq!(
        std::env::var_os("CODEX_HOME").map(std::path::PathBuf::from),
        Some(path.clone()),
        "Set CODEX_HOME to the isolated ANCHOR_DATA_DIR"
    );
    fs::create_dir_all(&path).unwrap();
    assert!(fs::read_dir(&path).unwrap().next().is_none());
    let ctx = Context::default();
    setup(&ctx);
    let mut d = Driver {
        ctx,
        app: Anchor::new_demo(),
        close_requested: false,
    };
    assert_eq!(path, d.app.store.root());
    d.app.act(Action::Edit(1));
    d.click("会话与跟进");
    d.click("领导刚问过");
    assert!(d.app.config.timeline.describe(1).contains("待回应"));
    d.click("已向领导汇报");
    d.click("确认有进展");
    d.click("关闭");
    d.app.act(Action::Focus);
    d.app.act(Action::Finish);
    d.click("保留进度，回到今日");
    assert!(d.app.panel.is_none() && !d.app.focus);
    d.app.act(Action::Inbox);
    d.click("编辑");
    assert!(matches!(d.app.panel, Some(Action::Edit(_))));
    d.click("关闭");
    d.app.act(Action::Study);
    d.frame(vec![]);
    d.frame(vec![]);
    d.frame(vec![eframe::egui::Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(d.app.panel.is_none());
    d.app.act(Action::Study);
    d.click("＋ 添加任务");
    assert_eq!(d.app.draft.project, "个人成长");
    d.click("保存");
    assert!(!d.app.notice.is_empty());
    d.frame(vec![]);
    assert!(d.ctx.memory(|m| m.focused().is_some()));
    d.click("阶段目标");
    d.frame(vec![eframe::egui::Event::Text("测试目标".into())]);
    d.click("阶段清单");
    d.click("＋ 检查项");
    assert_eq!(d.app.draft.steps.len(), 1);
    d.click("移除");
    assert!(d.app.draft.steps.is_empty());
    d.click("＋ 后续事项");
    assert_eq!(d.app.draft.later.len(), 1);
    d.click("移除");
    assert!(d.app.draft.later.is_empty());
    d.click("会话与跟进");
    d.click("基本信息");
    d.click("保存并设为今日重点");
    assert_eq!(active(&d.app.board).unwrap().title, "测试目标");
    d.app.act(Action::Finish);
    d.app.buffer.clear();
    d.click("确认完成阶段");
    assert!(d.app.notice.contains("填写"));
    d.app.buffer = "完成测试".into();
    d.click("确认完成阶段");
    assert_eq!(d.app.board.events.last().unwrap().text, "完成测试");
    d.app.act(Action::Done);
    d.click("重新打开   测试目标");
    assert!(!d.app.board.tasks.last().unwrap().done);
    d.app.act(Action::Plan);
    d.click("与 AI 调整计划");
    assert_eq!(d.app.panel, Some(Action::Discuss));
    d.click("配置模型服务");
    assert_eq!(d.app.panel, Some(Action::Settings));
    assert_eq!(d.app.tab, 1);
    d.click("返回工作台");
    let before = d.app.board.clone();
    d.app.config.endpoint = "https://example.invalid".into();
    d.app.act(Action::Discuss);
    d.app
        .discussion
        .simulate_reply(&before, r#"{"reply":"先验证，再联调","today":[4,2]}"#);
    d.frame(vec![]);
    assert_eq!(before, d.app.board);
    d.click("关闭");
    assert_eq!(before, d.app.board);
    d.app.act(Action::Discuss);
    d.click("确认采用计划");
    assert_eq!(d.app.board.current, 4);
    assert_eq!(
        ready(&d.app.board).map(|t| t.id).collect::<Vec<_>>(),
        [4, 2]
    );
    assert_eq!(
        d.app.board.tasks[0].status,
        before.tasks.iter().find(|t| t.id == 4).unwrap().status
    );
    d.app.config.endpoint.clear();
    d.app.act(Action::Plan);
    let n = ready(&d.app.board).count();
    d.click("移回收件箱");
    assert_eq!(ready(&d.app.board).count(), n - 1);
    d.click("加入今日");
    assert_eq!(ready(&d.app.board).count(), n);
    let current = d.app.board.current;
    d.click("设为重点");
    assert_ne!(d.app.board.current, current);
    d.app.input = "草稿".into();
    d.click("查看今日建议");
    assert_eq!(d.app.input, "草稿");
    d.click("复制建议");
    assert!(d.app.notice.contains("复制"));
    d.click("转为任务");
    assert_eq!(d.app.panel, Some(Action::New));
    d.click("关闭");
    assert!(d.app.panel.is_none());
    d.app.act(Action::Submit);
    d.click("确认记为进展");
    assert_eq!(d.app.board.events.last().unwrap().text, "草稿");
    for a in [Action::Prompt, Action::Report, Action::FinishDay] {
        d.app.act(a.clone());
        d.click("复制全文");
        assert!(d.app.notice.contains("复制"));
        if a != Action::Prompt {
            d.click("保存为 Markdown");
            assert!(d.app.notice.contains(".md"));
        }
        d.click("关闭");
    }
    d.app.act(Action::FinishDay);
    d.click("保存回顾并退出");
    assert!(d.close_requested);
    d.app.act(Action::Activity);
    d.click("接入 Codex");
    d.click("安装 Codex Skill");
    assert!(path.join("skills/anchor-report/SKILL.md").is_file());
    d.click("复制绑定指令");
    d.click("复制 MCP 配置");
    assert!(path.join("anchor-mcp-v05.mjs").is_file());
    d.click("测试汇报");
    assert_eq!(d.app.config.source(&path).poll(&[]).unwrap().len(), 1);
    d.click("Herdr 面板");
    d.click("待确认");
    d.click("复制目录");
    assert!(d.app.notice.contains("复制"));
    let update = Update {
        identity: None,
        id: "fixture".into(),
        task_id: d.app.board.current,
        summary: "验证汇报".into(),
        status: "已验证".into(),
        next: "继续".into(),
    };
    d.app.updates = vec![
        update.clone(),
        Update {
            id: "unmatched".into(),
            task_id: 0,
            ..update
        },
    ];
    d.click("确认并更新");
    assert_eq!(d.app.updates.len(), 1);
    assert_eq!(active(&d.app.board).unwrap().status, "已验证");
    d.click("忽略");
    assert!(d.app.updates.is_empty());
    d.app.act(Action::Settings);
    d.app.vault = path.display().to_string();
    d.app.settings.sync_markdown = true;
    assert!(d.app.settings.endpoint.is_empty());
    d.click("保存设置");
    assert_eq!(d.app.board.vault, path.display().to_string());
    assert!(path.join("Anchor/工作台.md").exists());
    d.app.act(Action::Settings);
    d.click("重新查看入门指导");
    assert_eq!(d.app.guide, Some(0));
    d.app.finish_guide();
    d.app.act(Action::Settings);
    d.click("模型服务");
    d.click("工作偏好");
    d.click("数据管理");
    d.click("导出到已保存的目录");
    assert!(path.join("Anchor/工作台.md").exists());
    d.click("导入 Markdown…");
    d.click("确认从 Obsidian 导入");
    assert!(d.app.notice.contains("导入"));
    d.app.act(Action::Settings);
    d.click("数据管理");
    d.click("清空工作记录…");
    d.click("取消，返回工作区");
    assert_eq!(d.app.panel, Some(Action::Settings));
    d.click("清空工作记录…");
    d.click("确认清空任务和成果");
    assert!(d.app.board.tasks.is_empty() && d.app.board.events.is_empty());
}
#[test]
#[ignore = "Local integration with one report sent by an authorized Herdr pane"]
fn real_report_to_weekly() {
    let path = std::path::PathBuf::from(std::env::var_os("ANCHOR_DATA_DIR").unwrap());
    assert!(
        path.parent().unwrap().canonicalize().unwrap()
            == std::path::Path::new("target").canonicalize().unwrap()
    );
    assert!(!path.exists());
    let ctx = Context::default();
    setup(&ctx);
    let mut d = Driver {
        ctx,
        app: Anchor::new_demo(),
        close_requested: false,
    };
    let source = FileSource("target/swarm-e2e/updates".into());
    let reports = source.poll(&[]).unwrap();
    assert!(!reports.is_empty());
    let summary = reports[0].summary.clone();
    assert!(!report(&d.app.board, true).contains(&summary));
    d.app.updates = reports;
    d.app.act(Action::Activity);
    d.click("确认并更新");
    assert!(report(&d.app.board, true).contains(&summary));
    let restored = Anchor::new();
    assert!(
        source.poll(&restored.config.reviewed).unwrap().len() < source.poll(&[]).unwrap().len()
    );
    assert!(report(&restored.board, false).contains(&summary));
    d.app.act(Action::Finish);
    d.click("确认完成阶段");
    assert!(
        d.app
            .board
            .tasks
            .iter()
            .any(|t| t.title == "并发测试" && !t.today && !t.done)
    );
}
