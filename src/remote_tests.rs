//! Run via node packaging/test-remote.cjs --cargo in the repository root.
//! Only the test sshd's fixture environment supplies a pane and Codex thread.
use crate::{execution::Execution, remote};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const HOST: &str = "anchor-loopback";

fn submit(config: &Path, run: &str) {
    // Simulate the external agent. The installed Skill discovers the REMOTE
    // marker and writes its own reports. No local test fixture writes JSON.
    let script=r#"import runpy, sys
from pathlib import Path
skill=Path.home()/'.codex/skills/anchor-report/scripts/report.py'
for seq,phase in enumerate(('started','progress','finished'),1):
    sys.argv=[str(skill),'--task','9','--run-id','RUN_ID','--seq',str(seq),'--phase',phase,'--summary','测试汇总 '+str(seq),'--next','请核对数据']
    runpy.run_path(str(skill),run_name='__main__')
"#.replace("RUN_ID",run);
    let mut child = Command::new("ssh.exe")
        .arg("-F")
        .arg(config)
        .args(["-T", "--", HOST, "python3", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "remote report.py failed: {}",
        output.status
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap().lines().count(), 3);
}

#[test]
#[ignore = "requires packaging/test-remote.cjs loopback fixture"]
fn loopback() {
    let config = fs::canonicalize(
        std::env::var_os("ANCHOR_TEST_SSH_CONFIG").expect("run packaging/test-remote.cjs --cargo"),
    )
    .unwrap();
    let target = fs::canonicalize("target").unwrap();
    let dir = config.parent().unwrap();
    assert_eq!(dir.parent(), Some(target.as_path()));
    assert!(
        dir.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("ssh-loopback-")
    );
    assert_eq!(config.file_name().unwrap(), "config");
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.starts_with("Host anchor-loopback\n    HostName 127.0.0.1\n"));
    let panes = remote::list(HOST).unwrap();
    assert_eq!(panes.len(), 1);
    let p = &panes[0];
    assert_eq!(
        (&*p.id, &*p.workspace, &*p.agent, &*p.status),
        ("w2:p2", "w2", "codex", "idle")
    );

    assert_eq!(p.name(), "Build Panel");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut stale = p.clone();
    stale.terminal_id = "previous".into();
    assert!(
        remote::ask(HOST, &stale, "test-subject", &cancel)
            .unwrap_err()
            .contains("另一个终端")
    );
    assert_eq!(
        remote::ask(HOST, p, "test-subject", &cancel).unwrap(),
        "patch ready"
    );

    let home = dir.join("remote-home");
    let skill = home.join(".codex/skills/anchor-report");
    assert!(!skill.exists());
    remote::deploy(HOST).unwrap();
    assert!(skill.join("REMOTE").is_file());
    assert_eq!(
        fs::read(skill.join("scripts/report.py")).unwrap(),
        include_bytes!("../plugins/codex/anchor-report/scripts/report.py").as_slice()
    );
    remote::deploy(HOST).unwrap();
    let backups = fs::read_dir(home.join(".codex/anchor-backups"))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(backups.len(), 1);
    assert!(backups[0].path().join("SKILL.md").is_file());

    let mut execution = Execution::default();
    execution.start(0, 9, "合成测试工作", "汇总样例数据");
    let runs = [execution.run().to_owned()];
    assert!(remote::poll(HOST, &runs).unwrap().is_empty());
    submit(&config, &runs[0]);
    assert!(
        remote::poll(HOST, &[format!("ax1-{}", "b".repeat(32))])
            .unwrap()
            .is_empty()
    );
    let updates = remote::poll(HOST, &runs).unwrap();
    assert_eq!(updates.len(), 3);
    let delta = remote::poll_since(HOST, &[(runs[0].clone(), 2)]).unwrap();
    assert_eq!(delta.len(), 1);
    assert_eq!(delta[0].id, updates[2].id);
    assert!(
        remote::poll_since(HOST, &[(runs[0].clone(), 3)])
            .unwrap()
            .is_empty()
    );
    let expected = Some((HOST, p.id.as_str()));
    assert!(!execution.receive_from(&updates[0], HOST, Some((HOST, "wrong-pane"))));
    for (i, u) in updates.iter().enumerate() {
        assert_eq!(u.summary, format!("测试汇总 {}", i + 1));
        assert_eq!(u.next, "请核对数据");
        assert_eq!(u.identity.as_ref().unwrap().thread, "fixture-thread");
        assert!(execution.receive_from(u, HOST, expected));
        assert!(!execution.receive_from(u, HOST, expected));
        assert_eq!(execution.review().is_some(), i == 2);
    }
    assert_eq!(execution.status(), "待我确认");
    assert!(execution.review().unwrap().contains("测试汇总 3"));
    assert_eq!(execution.source(), HOST);
    desktop_flow(&config);
}
fn desktop_flow(config: &Path) {
    use crate::{Action, Anchor, Board, Step, Task};
    use eframe::egui::*;
    let mut app = Anchor::new();
    assert_eq!(
        app.store.root().canonicalize().unwrap(),
        config.parent().unwrap().join("local")
    );
    assert!(app.board.tasks.is_empty());
    app.finish_guide();
    let t = Task {
        id: 9,
        title: "合成数据核对".into(),
        steps: vec![Step {
            text: "整理首轮数据".into(),
            ..Default::default()
        }],
        today: true,
        ..Default::default()
    };
    assert!(app.commit(Board {
        tasks: vec![t],
        current: 9,
        ..Default::default()
    }));
    let ctx = Context::default();
    crate::setup(&ctx);
    ctx.style_mut(|s| s.animation_time = 0.);
    let frame = |a: &mut Anchor, events| {
        a.pump_remote(&ctx);
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1240., 848.))),
                events,
                ..Default::default()
            },
            |c| a.desktop(c),
        );
        assert!(a.error.is_empty(), "{}", a.error);
        out
    };
    let find = |a: &mut Anchor, name: &str| {
        for _ in 0..3 {
            frame(a, vec![]);
        }
        for _ in 0..120 {
            let out = frame(a, vec![]);
            // Prefer the exact button text when a hint mentions the same action.
            if let Some((_, pos)) = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    epaint::Shape::Text(t) if t.galley.text().contains(name) => {
                        Some((t.galley.text() != name, t.pos + t.galley.size() * 0.5))
                    }
                    _ => None,
                })
                .min_by_key(|(partial, _)| *partial)
            {
                return pos;
            }
            std::thread::sleep(std::time::Duration::from_millis(35));
        }
        panic!("missing {name}");
    };
    let click = |a: &mut Anchor, name: &str| {
        let pos = find(a, name);
        frame(a, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                a,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    };
    app.act(Action::Settings);
    click(&mut app, "远程连接");
    click(&mut app, "例如 gpu-lab");
    frame(&mut app, vec![Event::Text(HOST.into())]);
    click(&mut app, "添加并检查连接");
    assert_eq!(app.config.servers, vec![HOST]);
    find(&mut app, "已连接 · 1 个面板");
    click(&mut app, "部署或更新 Skill");
    find(&mut app, "已部署 anchor-report");
    click(&mut app, "返回工作台");
    app.act(Action::Expand(9));
    click(&mut app, "自动识别");
    click(&mut app, "Build Panel");
    let dest = app.board.tasks[0].destination().unwrap();
    assert_eq!((dest.server.as_str(), dest.pane.as_str()), (HOST, "w2:p2"));
    click(&mut app, "Codex 会话");
    click(&mut app, "复制步骤指令");
    assert!(app.board.tasks[0].execution.waiting());
    let pending = app.opportunities.list(&app.board);
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].step, Some(0));
    assert!(app.board.tasks[0].execution.pending_prompt().is_some());
    submit(config, app.board.tasks[0].execution.run());
    app = Anchor::new();
    app.act(Action::Expand(9));
    find(&mut app, "确认验收");
    assert!(app.opportunities.list(&app.board).is_empty());
    let t = &app.board.tasks[0];
    assert!(!t.steps[0].done && app.board.events.is_empty());
    assert_eq!(t.destination().unwrap().thread, "fixture-thread");
    assert_eq!(t.execution.source(), HOST);
    click(&mut app, "确认验收");
    let mut app = Anchor::new();
    assert!(app.board.tasks[0].steps[0].done);
    assert_eq!(app.board.events.len(), 1);
    assert!(app.board.events[0].text.contains("测试汇总 3"));
    assert_eq!(
        app.board.tasks[0].destination().unwrap().thread,
        "fixture-thread"
    );
    app.act(Action::Expand(9));
    // Egui persists the disclosure state within this process.
    click(&mut app, "Codex 会话");
    click(&mut app, "解除会话绑定");
    assert_eq!(Anchor::new().board.tasks[0].destination(), None);
    app.act(Action::Settings);
    click(&mut app, "远程连接");
    click(&mut app, "移除连接");
    assert!(Anchor::new().config.servers.is_empty());
}
