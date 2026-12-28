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
    pub title: String,
}

impl Pane {
    pub fn name(&self) -> &str {
        let title = self.title.trim();
        if title.is_empty() { &self.id } else { title }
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
