//! Synchronous, user-selected SSH transport. Run on a worker, never on the UI thread.
use crate::services::Update;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const HELPER: &str = include_str!("remote.py");
const MAX_RESPONSE: usize = 2 * 1024 * 1024;
#[derive(Clone, Debug, Deserialize)]
pub struct Pane {
    pub id: String,
    pub agent: String,
    pub status: String,
    pub workspace: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub terminal_id: String,
    #[serde(default)]
    pub title: String,
}

impl Pane {
    pub fn name(&self) -> &str {
        let label = self.label.trim();
        if !label.is_empty() {
            return label;
        }
        let title = self.title.trim();
        if title.is_empty() { &self.id } else { title }
    }
    pub fn display_name(&self, alias: &str) -> String {
        let location =
            if self.workspace.is_empty() || self.id.starts_with(&format!("{}:", self.workspace)) {
                format!("{alias} / {}", self.id)
            } else {
                format!("{alias} / {} / {}", self.workspace, self.id)
            };
        if self.name() == self.id {
            format!("{} · {}", self.id, alias)
        } else {
            format!("{} · {location}", self.name())
        }
    }
}

/// Require a host alias, never a command line, URL, or user@host.
pub fn valid_alias(alias: &str) -> bool {
    alias.len() <= 128
        && alias
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && alias
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn script(request: &Value) -> String {
    // ASCII only, including long embedded Unicode Skill files. No Python or shell escaping of user data.
    use std::fmt::Write as _;
    let mut payload = format!("{HELPER}\nmain(json.loads(bytes.fromhex('");
    for byte in request.to_string().bytes() {
        write!(payload, "{byte:02x}").unwrap();
    }
    payload.push_str("')))\n");
    payload
}
fn request(alias: &str, req: Value) -> Result<Value, String> {
    if !valid_alias(alias) {
        return Err("请填写 SSH 配置中的主机别名。".into());
    }
    let mut cmd = Command::new("ssh");
    #[cfg(test)]
    {
        let config = std::env::var_os("ANCHOR_TEST_SSH_CONFIG")
            .and_then(|p| std::fs::canonicalize(p).ok())
            .ok_or("测试必须指定隔离的 SSH 配置。")?;
        let root = std::fs::canonicalize("target").map_err(|_| "缺少测试目录。")?;
        if !config.starts_with(root) || !config.is_file() {
            return Err("SSH 测试配置必须位于 target 下。".into());
        }
        cmd.arg("-F").arg(config);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    for option in [
        "BatchMode=yes",
        "StrictHostKeyChecking=yes",
        "ClearAllForwardings=yes",
        "ForwardAgent=no",
        "ForwardX11=no",
        "ConnectTimeout=6",
        "ConnectionAttempts=1",
        "ControlMaster=no",
        "ControlPath=none",
        "UpdateHostKeys=no",
        "PermitLocalCommand=no",
    ] {
        cmd.args(["-o", option]);
    }
    let mut child = cmd
        .args(["-T", "--", alias, "python3", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "无法启动 SSH，请检查 OpenSSH 客户端。")?;
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let payload = script(&req);
    thread::spawn(move || {
        let _ = stdin.write_all(payload.as_bytes());
    });
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let result = stdout
            .take(MAX_RESPONSE as u64 + 1)
            .read_to_end(&mut buf)
            .map(|_| buf);
        let _ = tx.send(result);
    });
    let timeout = "SSH 请求超时，请检查主机和远端服务。";
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(35)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(timeout.into());
            }
        }
    };
    match status.code() {
        Some(0) => (),
        Some(4) => return Err("远程响应超过 2 MiB，请检查当前执行的汇报大小。".into()),
        Some(255) => return Err("SSH 连接失败，请核对别名、已知主机记录及免交互登录。".into()),
        _ => {
            return Err(match req["op"].as_str() {
                Some("list") => "无法列出面板，请检查远程 Python 3、Herdr 和服务状态。",
                Some("ask_send") | Some("ask_read") => {
                    "远端询问脚本异常退出，请检查 Python 和 Herdr 版本。"
                }
                Some("deploy") => "部署失败，请检查远程 Python 3、目录权限和已有 Skill。",
                _ => "无法读取远程汇报，请检查 Python 3 和目录权限。",
            }
            .into());
        }
    }
    let data = rx
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| timeout)?
        .map_err(|_| "SSH 响应读取失败。")?;
    if data.len() > MAX_RESPONSE {
        return Err("远程响应超过 2 MiB。".into());
    }
    serde_json::from_slice(&data)
        .map_err(|_| "远程响应格式有误，请检查非交互 SSH 的额外输出。".into())
}

pub fn list(alias: &str) -> Result<Vec<Pane>, String> {
    serde_json::from_value(request(alias, json!({"op":"list"}))?)
        .map_err(|_| "无法识别远程 Herdr 面板列表。".into())
}

// Errors that can be retried are limited to reads. Never replay an agent prompt.
fn ask_error(value: &Value) -> Option<(&'static str, bool)> {
    let code = value.get("error")?.as_str()?;
    Some(match code {
        "missing" => ("面板已关闭，请刷新并重新选择。", false),
        "replaced" => ("面板已换成另一个终端，请刷新并重新选择。", false),
        "busy" => ("Codex 正忙，未发送提问。请等面板空闲后重试。", false),
        "blocked" => ("Codex 正在等待输入，请先在面板处理提示。", false),
        "other_agent" => ("该面板已切换到其他应用，请重新选择 Codex。", false),
        "unidentified" => ("Herdr 暂未识别到 Codex，请刷新面板。", true),
        "pane_list_timeout" => ("Herdr 获取面板列表超时。", true),
        "pane_list_failed" => ("Herdr 无法列出面板，请检查服务状态。", true),
        "pane_read_timeout" => ("Herdr 读取回复超时。", true),
        "pane_read_failed" => ("Herdr 无法读取回复，请检查面板是否仍在线。", true),
        "agent_prompt_failed" | "agent_prompt_timeout" => {
            ("Herdr 未确认发送，请查看面板是否已收到提问。", false)
        }
        "bad_summary" => ("摘要为空或超过 6000 字，请缩小问题范围。", false),
        "too_large" => ("Herdr 输出超过 1 MiB。", false),
        "launch" => (
            "无法启动 Herdr，请检查非交互 SSH 环境中的可执行文件。",
            false,
        ),
        "timeout" => ("Herdr 命令超时。", true),
        _ => ("Herdr 返回的数据格式异常。", true),
    })
}

/// Ask one selected, unchanged Codex terminal for a bounded summary. Run on a worker.
pub fn ask(
    alias: &str,
    pane: &Pane,
    raw: &str,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<String, String> {
    use std::sync::atomic::Ordering;
    if pane.terminal_id.is_empty()
        || !pane.agent.eq_ignore_ascii_case("codex")
        || !(pane.status.eq_ignore_ascii_case("idle") || pane.status.eq_ignore_ascii_case("done"))
    {
        return Err("请选择空闲或已完成的 Codex 面板，并刷新终端信息。".into());
    }
    if raw.trim().is_empty() || raw.len() > 32000 {
        return Err("询问内容为空或过长。".into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("已取消远程询问。".into());
    }
    let token = request(
        alias,
        json!({"op":"ask_send", "pane":pane.id, "terminal_id":pane.terminal_id, "raw":raw}),
    )?;
    if let Some((e, _)) = ask_error(&token) {
        return Err(format!("询问阶段 · {e}"));
    }
    let token = token
        .as_str()
        .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("远程询问标识无效。")?;
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut failures = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("已取消远程询问。".into());
        }
        if Instant::now() >= deadline {
            return Err("提问已发送，120 秒内未读到完整的回复标记。请查看面板中的回复。".into());
        }
        let response = request(
            alias,
            json!({"op":"ask_read", "pane":pane.id, "terminal_id":pane.terminal_id, "token":token}),
        );
        if cancel.load(Ordering::Relaxed) {
            return Err("已取消远程询问。".into());
        }
        let problem = match response {
            Err(e) => Some(e),
            Ok(v) if v.is_null() => None,
            Ok(Value::String(text)) if !text.trim().is_empty() => return Ok(text),
            Ok(v) => match ask_error(&v) {
                Some((e, true)) => Some(e.to_owned()),
                Some((e, false)) => return Err(format!("已发送，读取回复时发现 · {e}")),
                None => return Err("已发送，但远程摘要格式无效。".into()),
            },
        };
        if let Some(e) = problem {
            failures += 1;
            if failures >= 3 {
                return Err(format!("提问已发送，连续 3 次读取失败 · {e}"));
            }
        } else {
            failures = 0;
        }
        for _ in 0..10 {
            if cancel.load(Ordering::Relaxed) {
                return Err("已取消远程询问。".into());
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

fn install_request() -> Value {
    json!({"op":"deploy",
        "skill":include_str!("../plugins/codex/anchor-report/SKILL.md"),
        "report":include_str!("../plugins/codex/anchor-report/scripts/report.py")})
}
pub fn deploy(alias: &str) -> Result<String, String> {
    match request(alias, install_request())?.as_str() {
        Some("") => Ok("已部署 anchor-report，汇报目录为 ~/.anchor/reports。".into()),
        Some(path) => Ok(format!("已部署 anchor-report。原版本已备份至 {path}")),
        None => Err("远程部署结果无法确认。".into()),
    }
}
fn valid_run(run: &str) -> bool {
    run.strip_prefix("ax1-").is_some_and(|s| {
        s.len() == 32
            && s.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    })
}
fn reports(value: Value, runs: &[String]) -> Result<Vec<Update>, String> {
    let Value::Array(rows) = value else {
        return Err("远程汇报格式无效。".into());
    };
    let mut updates: Vec<Update> = rows
        .into_iter()
        .filter_map(|v| {
            if serde_json::to_vec(&v).ok()?.len() >= 65536 {
                return None;
            }
            let u: Update = serde_json::from_value(v).ok()?;
            let (run, _) = u.id.split_once('.')?;
            (runs.iter().any(|r| r == run)
                && u.task_id != 0
                && !u.summary.trim().is_empty()
                && !u.next.trim().is_empty())
            .then_some(u)
        })
        .collect();
    updates.sort_by(|a, b| a.id.cmp(&b.id));
    updates.dedup_by(|a, b| a.id == b.id);
    Ok(updates)
}
#[cfg(test)]
pub fn poll(alias: &str, runs: &[String]) -> Result<Vec<Update>, String> {
    poll_since(
        alias,
        &runs.iter().map(|r| (r.clone(), 0)).collect::<Vec<_>>(),
    )
}
pub fn poll_since(alias: &str, cursors: &[(String, u32)]) -> Result<Vec<Update>, String> {
    let runs: Vec<_> = cursors.iter().map(|(run, _)| run.clone()).collect();
    if runs.is_empty() {
        return Ok(vec![]);
    }
    if !runs.iter().all(|s| valid_run(s)) {
        return Err("执行标识无效。".into());
    }
    // Discovery probes never disclose a full fresh run ID to other configured machines.
    // A prefix collision can only fetch extra candidates. Validate full IDs locally.
    let mut after = std::collections::BTreeMap::new();
    for (run, seq) in cursors {
        after
            .entry(&run[..20])
            .and_modify(|old: &mut u32| *old = (*old).min(*seq))
            .or_insert(*seq);
    }
    reports(request(alias, json!({"op":"poll","after":after}))?, &runs)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pane_title_and_fallback() {
        let mut pane: Pane = serde_json::from_str(
            r#"{"id":"w2:p2","agent":"codex","status":"idle","workspace":"w2","title":" Test Panel "}"#,
        )
        .unwrap();
        assert_eq!(pane.name(), "Test Panel");
        pane.title.clear();
        assert_eq!(pane.name(), "w2:p2");
        let old: Pane =
            serde_json::from_str(r#"{"id":"w2:p3","agent":"","status":"","workspace":"w2"}"#)
                .unwrap();
        assert_eq!(old.name(), "w2:p3");
        assert!(old.terminal_id.is_empty());
        pane.label = " slave ".into();
        assert_eq!(pane.name(), "slave");
        assert_eq!(pane.display_name("server-a"), "slave · server-a / w2:p2");
    }
    #[test]
    fn ask_rejects_unavailable_panes_before_ssh() {
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let mut pane: Pane = serde_json::from_value(json!({"id":"w1:p1", "agent":"codex", "status":"working", "workspace":"w1", "terminal_id":"t1"})).unwrap();
        assert!(ask("unused", &pane, "询问", &cancel).is_err());
        pane.status = "idle".into();
        pane.agent = "other".into();
        assert!(ask("unused", &pane, "询问", &cancel).is_err());
        pane.agent = "codex".into();
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(ask("unused", &pane, "询问", &cancel).is_err());
    }
    #[test]
    #[ignore = "requires Python 3"]
    fn helper_labels_match_workspace_and_fall_back() {
        let mut command = if cfg!(windows) {
            let mut c = Command::new("py");
            c.arg("-3");
            c
        } else {
            Command::new("python3")
        };
        let mut child = command.arg("-").stdin(Stdio::piped()).spawn().unwrap();
        let test = r#"
calls=[]
def fake(*args):
    calls.append(args)
    if args == ('pane','list'):
        return json.dumps({'result':{'panes':[{'pane_id':'p2','workspace_id':'w2','tab_id':'t1','terminal_title':'title2'}, {'pane_id':'p1','workspace_id':'w1','tab_id':'t1','terminal_title':'title1'}, {'pane_id':'p3','workspace_id':'w3','tab_id':'t1'}, {'pane_id':'p4','workspace_id':'w4','tab_id':'bad','terminal_title':'fallback'}]}}).encode()
    if args == ('tab','list'):
        return json.dumps({'result':{'tabs':[{'workspace_id':'w1','tab_id':'t1','label':'master'}, {'workspace_id':'w3','tab_id':'t1','label':'master'}, {'workspace_id':'w2','tab_id':'t1','label':'slave'}, {'workspace_id':'w2','tab_id':'bad','label':'wrong'}]}}).encode()
    raise ValueError()
herdr = fake
rows=panes(True)
assert [row['label'] for row in rows] == ['slave','master','master','']
assert rows[3]['title'] == 'fallback' and calls.count(('tab','list')) == 1
calls.clear(); panes(); assert ('tab','list') not in calls
def broken(*args):
    if args == ('tab','list'): raise AskError('old_version')
    return fake(*args)
herdr = broken
assert [row['label'] for row in panes(True)] == ['', '', '', '']
"#;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(format!("{HELPER}\n{test}").as_bytes())
            .unwrap();
        assert!(child.wait().unwrap().success());
    }
    #[test]
    fn aliases_and_runs_are_data() {
        assert!(valid_alias("build-02.lab_1"));
        for name in [
            "",
            "-F",
            "user@host",
            "host;cmd",
            "a\nb",
            "host:22",
            "abc xyz",
            "/tmp/foo",
        ] {
            assert!(!valid_alias(name));
            assert!(list(name).is_err());
        }
        assert!(valid_run("ax1-0123456789abcdef0123456789abcdef"));
        assert!(poll("not-used", &[]).unwrap().is_empty());
        assert!(poll("not-used", &["legacy".into()]).is_err());
    }

    #[test]
    #[ignore = "requires Python 3"]
    fn helper_extracts_only_delimited_summary() {
        let mut command = if cfg!(windows) {
            let mut c = Command::new("py");
            c.arg("-3");
            c
        } else {
            Command::new("python3")
        };
        let mut child = command.arg("-").stdin(Stdio::piped()).spawn().unwrap();
        let test = r#"
assert callable(herdr)
req = {'pane':'w1:p1', 'terminal_id':'term1', 'raw':'请总结'}
token = 'a' * 32
state = {'terminal_id':'term1', 'screen':''}
def fake(*args):
    if args[:2] == ('pane', 'list'):
        return json.dumps({'result':{'panes':[{'pane_id':'w1:p1','terminal_id':state['terminal_id'],'agent':'codex','agent_status':'idle'}]}}).encode()
    if args[:2] == ('agent', 'prompt'):
        assert 'ANCHOR_BEGIN_' + token not in args[3]
        assert 'ANCHOR_END_' + token not in args[3]
        assert '不要使用工具' in args[3] and '请总结' in args[3]
        return b'{}'
    return state['screen'].encode('utf-8')
herdr = fake
uuid.uuid4 = lambda: type('U', (), {'hex':token})()
assert ask_send(req) == token
req['token'] = token
state['screen'] = 'echo ANCHOR_BEGIN_ 与 ' + token + '\n中文回显'
assert ask_read(req) is None
state['screen'] = '旧内容\nANCHOR_BEGIN_' + token + '\n第一行中文\n第二行\nANCHOR_END_' + token + '\n其他内容'
assert ask_read(req) == '第一行中文\n第二行'
state['terminal_id'] = 'replaced'
try:
    ask_read(req)
    raise AssertionError('changed terminal accepted')
except ValueError:
    pass
"#;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(format!("{HELPER}\n{test}").as_bytes())
            .unwrap();
        assert!(child.wait().unwrap().success());
    }

    // Purely local fake HOME. Neither test path launches SSH nor touches a terminal.
    #[test]
    #[ignore = "requires Python 3 and an isolated target directory"]
    fn helper_install_backup_and_filter() {
        use std::fs;
        let root = fs::canonicalize("target")
            .unwrap()
            .join(format!("remote-helper-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let run = |req: Value| {
            let mut child = Command::new("python")
                .args(["-B", "-"])
                .current_dir(&root)
                .env("HOME", &root)
                .env("USERPROFILE", &root)
                .env("CODEX_HOME", root.join(".codex"))
                .env("ANCHOR_INBOX", root.join(".anchor/reports"))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(script(&req).as_bytes())
                .unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success());
            serde_json::from_slice::<Value>(&out.stdout).unwrap()
        };
        assert_eq!(run(install_request()), "");
        let skill = root.join(".codex/skills/anchor-report");
        for name in ["SKILL.md", "scripts/report.py", "REMOTE"] {
            assert!(skill.join(name).is_file());
        }
        fs::write(skill.join("keep"), "mine").unwrap();
        let backup = run(install_request());
        assert_eq!(
            fs::read_to_string(std::path::Path::new(backup.as_str().unwrap()).join("keep"))
                .unwrap(),
            "mine"
        );
        let id = "ax1-0123456789abcdef0123456789abcdef";
        let folder = root.join(".anchor/reports");
        let put = |name: &str, seq: u32, summary: &str| {
            let phase = if seq == 1 { "started" } else { "progress" };
            let key = format!("{name}.{seq:010}.{phase}.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
            let event = json!({"id":key,"task_id":1,"status":"ok","summary":summary,"next":"next"});
            fs::write(folder.join(format!("{key}.json")), event.to_string()).unwrap();
        };
        put(id, 2, "second");
        put(id, 1, "first");
        put(id, 3, &"x".repeat(65536));
        put("ax1-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 1, "stale");
        let result = reports(
            run(json!({"op":"poll","after":{(&id[..20]):0}})),
            &[id.to_owned()],
        )
        .unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].summary, "first");
        assert_eq!(result[1].summary, "second");
        fs::remove_dir_all(&root).unwrap();
    }
}
