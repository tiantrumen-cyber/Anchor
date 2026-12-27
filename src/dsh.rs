//! Isolated DeepSeek Harness SDK session. Only the local relay sees this process.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const PROFILE: &str = include_str!("../plugins/dsh/planner.yml");
const RUNTIME: &str = "deepseek-harness-sdk-runtime-win-x64.exe";
const FAILED: &str = "DSH 会话失败，请检查运行时与模型设置";

struct Home(PathBuf);
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// The bundled 0.3.0rc2 SEA loader looks up native addons under a case-sensitive
// virtual C:\snapshot (or V:\snapshot). Windows itself accepts c: as well.
#[cfg(windows)]
fn loader_dir(home: &std::path::Path, system: Option<PathBuf>) -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let supported = |p: &std::path::Path| {
        matches!(p.as_os_str().encode_wide().next(), Some(67 | 99 | 86 | 118)) && p.is_absolute()
    };
    let base = if supported(home) {
        home
    } else {
        system
            .as_deref()
            .filter(|p| supported(p))
            .unwrap_or_else(|| std::path::Path::new(r"C:\"))
    };
    let mut path: Vec<_> = base.as_os_str().encode_wide().collect();
    path[0] = (path[0] as u8).to_ascii_uppercase() as u16;
    std::ffi::OsString::from_wide(&path).into()
}

fn local_relay(url: &str) -> bool {
    url.strip_prefix("http://127.0.0.1:")
        .and_then(|s| s.strip_suffix("/v1"))
        .and_then(|port| port.parse::<u16>().ok().map(|p| (p, port)))
        .is_some_and(|(p, port)| p > 0 && p.to_string() == port)
}

pub fn run(system: &str, user: &str, relay: &str, token: &str) -> Result<String, String> {
    if !local_relay(relay) || token.is_empty() || user.trim().is_empty() {
        return Err("DSH 本地连接参数无效".into());
    }
    let exe = match std::env::var_os("ANCHOR_DSH_PATH") {
        Some(path) => PathBuf::from(path),
        None => std::env::current_exe()
            .map_err(|_| FAILED)?
            .with_file_name("runtime")
            .join(RUNTIME),
    };
    if !exe.is_absolute() || !exe.is_file() {
        return Err("未找到内置 DSH 运行时，请检查安装目录".into());
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| FAILED)?
        .as_nanos();
    let path = std::env::temp_dir().join(format!("anchor-dsh-{}-{stamp}", std::process::id()));
    fs::create_dir(&path).map_err(|_| "无法创建 DSH 临时目录")?;
    let home = Home(path);
    let patch = home.0.join("planner.yml");
    fs::write(&patch, PROFILE).map_err(|_| "无法准备 DSH 会话")?;
    let mut command = Command::new(exe);
    command.env_clear().current_dir(&home.0);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
        // Only the bootstrap directory is adjusted. All session data remains in home.
        command.current_dir(loader_dir(
            &home.0,
            std::env::var_os("SystemRoot").map(PathBuf::from),
        ));
        for name in ["SystemRoot", "WINDIR"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
    }
    for name in [
        "DSH_HOME",
        "TEMP",
        "TMP",
        "TMPDIR",
        "PKG_NATIVE_CACHE_PATH",
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
    ] {
        command.env(name, &home.0);
    }
    let mut child = command
        .args(["--profile", "sdk-minimal", "--patch"])
        .arg(&patch)
        .env("ANCHOR_RELAY_URL", relay)
        .env("ANCHOR_RELAY_TOKEN", token)
        .env("DSH_SYSTEM_PROMPT", system)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "无法启动内置 DSH 运行时")?;
    let input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let init = json!({"cwd":home.0, "provider":"anchor", "model":"anchor"});
    let prompt = json!({"sessionId":"anchor", "contentBlocks":[{"type":"text","text":user}]});
    let (tx, rx) = mpsc::sync_channel(1);
    let worker = thread::spawn(move || {
        let mut output = BufReader::new(output);
        let result = exchange(input, &mut output, init, prompt);
        let _ = tx.send(result);
        let _ = std::io::copy(&mut output, &mut std::io::sink());
    });
    let result = rx
        .recv_timeout(Duration::from_secs(120))
        .unwrap_or(Err("DSH 响应超时"));
    // Wait briefly for the acknowledged shutdown to release persistence handles.
    for _ in 0..50 {
        if result.is_err() || matches!(child.try_wait(), Ok(Some(_))) {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    let _ = worker.join();
    result.map_err(str::to_owned)
}

fn exchange(
    mut writer: impl Write,
    mut reader: impl BufRead,
    init: Value,
    prompt: Value,
) -> Result<String, &'static str> {
    let mut answer = String::new();
    let mut complete = false;
    for (id, method, params) in [
        (1, "initialize", init),
        (2, "session/prompt", prompt),
        (3, "session/wait", json!({"sessionId":"anchor"})),
        (4, "shutdown", json!({})),
    ] {
        let stage = match id {
            1 => "DSH 初始化失败，请检查安装目录中的运行时",
            2 => "DSH 未能创建本次会话，请检查临时目录是否可写",
            3 => "DSH 在等待模型结果时中断，请重试",
            _ => "DSH 未能正常结束会话",
        };
        let request = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        writeln!(writer, "{request}")
            .and_then(|_| writer.flush())
            .map_err(|_| stage)?;
        loop {
            let mut line = String::new();
            reader
                .by_ref()
                .take(4 * 1024 * 1024)
                .read_line(&mut line)
                .map_err(|_| stage)?;
            if !line.ends_with('\n') {
                return Err(stage);
            }
            let msg: Value = serde_json::from_str(&line)
                .map_err(|_| "DSH 返回格式异常，请检查内置运行时版本")?;
            if msg.get("id").is_some() {
                if msg["id"] != id || msg.get("result").is_none() || msg.get("error").is_some() {
                    return Err(stage);
                }
                if id == 1 && msg["result"]["serverInfo"]["name"] != "deepseek-harness-sdk-runtime"
                {
                    return Err(stage);
                }
                break;
            }
            if msg["method"] != "session.event" || msg["params"]["sessionId"] != "anchor" {
                continue;
            }
            let event = &msg["params"]["event"];
            let data = &event["data"];
            match event["type"].as_str() {
                Some("assistant/message") => {
                    let blocks = data.get("message").unwrap_or(data)["content"]
                        .as_array()
                        .ok_or(FAILED)?;
                    answer = blocks
                        .iter()
                        .filter(|b| b["type"] == "text")
                        .filter_map(|b| b["text"].as_str())
                        .collect();
                }
                Some("turn/end") => complete = data["reason"]["kind"] == "completed",
                Some("tool/call") => return Err("DSH 规划模式不允许执行工具"),
                _ => {}
            }
        }
    }
    if complete && !answer.trim().is_empty() {
        Ok(answer)
    } else {
        Err(if complete {
            "DSH 未返回可用文本，请检查模型配置"
        } else {
            "DSH 执行未完成，请重试或检查模型连接"
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[cfg(windows)]
    #[test]
    fn loader_drive_case() {
        for (home, root, expected) in [
            (
                r"c:\usertemp\AppData\Local\Temp",
                r"C:\Windows",
                r"C:\usertemp\AppData\Local\Temp",
            ),
            (r"C:\用户\临时 目录", r"C:\Windows", r"C:\用户\临时 目录"),
            (r"d:\test", r"c:\Windows", r"C:\Windows"),
            (r"v:\Temp", r"C:\Windows", r"V:\Temp"),
        ] {
            assert_eq!(
                loader_dir(home.as_ref(), Some(root.into())).as_os_str(),
                std::ffi::OsStr::new(expected)
            );
        }
    }
    #[test]
    fn only_local_anchor_relay() {
        assert!(local_relay("http://127.0.0.1:1/v1"));
        for url in [
            "http://127.0.0.1:0/v1",
            "http://127.0.0.1:1@host/v1",
            "https://example.org/v1",
            "http://127.0.0.1:65536/v1",
        ] {
            assert!(!local_relay(url));
        }
    }

    #[test]
    #[ignore = "requires bundled runtime or ANCHOR_DSH_PATH"]
    fn embedded_runtime_local_relay() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let relay = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut len = 0;
            let mut bearer = false;
            for line in reader.by_ref().lines() {
                let line = line.unwrap().to_ascii_lowercase();
                if line.is_empty() {
                    break;
                }
                if let Some(value) = line.strip_prefix("content-length: ") {
                    len = value.parse().unwrap();
                }
                if line == "authorization: bearer local-test-only" {
                    bearer = true;
                }
                if line.starts_with("post ") {
                    assert!(line.starts_with("post /v1/chat/completions "));
                }
            }
            assert!(bearer);
            let mut data = vec![0; len];
            reader.read_exact(&mut data).unwrap();
            let body: Value = serde_json::from_slice(&data).unwrap();
            assert_eq!(body["model"], "anchor");
            assert_eq!(body["stream"], true);
            assert!(body["tools"].as_array().is_none_or(Vec::is_empty));
            assert_eq!(body["messages"].as_array().unwrap().len(), 2);
            assert!(matches!(
                body["messages"][0]["role"].as_str(),
                Some("system" | "developer")
            ));
            assert_eq!(body["messages"][1]["role"], "user");
            assert!(
                body["messages"][0]["content"]
                    .to_string()
                    .contains("规划测试")
            );
            assert!(
                body["messages"][1]["content"]
                    .to_string()
                    .contains("合成任务")
            );
            let chunk = json!({"id":"chatcmpl-anchor","object":"chat.completion.chunk","created":1,"model":"anchor","choices":[{"index":0,"delta":{"role":"assistant","content":"离线通过"},"finish_reason":"stop"}]});
            let sse = format!("data: {chunk}\n\ndata: [DONE]\n\n");
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{sse}",sse.len()).unwrap();
        });
        let output = run("规划测试", "合成任务", &relay, "local-test-only").unwrap();
        assert_eq!(output, "离线通过");
        server.join().unwrap();
    }
}
