//! One local, single-use transport per DSH turn. No upstream credentials leave Rust.
use crate::{dsh, providers::ChatAdvisor};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};
fn read(s: &TcpStream, token: &str) -> Option<Value> {
    s.set_nonblocking(false).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    let mut r = BufReader::new(s);
    let mut n = None;
    let mut authorized = false;
    {
        let mut head = (&mut r).take(16384).lines();
        if head.next()?.ok()? != "POST /v1/chat/completions HTTP/1.1" {
            return None;
        }
        loop {
            let l = head.next()?.ok()?;
            if l.is_empty() {
                break;
            }
            let (k, v) = l.split_once(':')?;
            if k.eq_ignore_ascii_case("authorization") {
                authorized = v.trim() == format!("Bearer {token}");
            }
            if k.eq_ignore_ascii_case("content-length") {
                n = Some(v.trim().parse::<usize>().ok()?);
            }
        }
    }
    if !authorized || n? > 2_097_152 {
        return None;
    }
    let mut buf = vec![0; n?];
    r.read_exact(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}
fn content(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        return Some(s.into());
    }
    Some(
        v.as_array()?
            .iter()
            .map(|item| item["text"].as_str())
            .collect::<Option<Vec<_>>>()?
            .join("\n"),
    )
}
fn forward(a: &ChatAdvisor, body: Value, probe: bool) -> Result<String, String> {
    let bad = "DSH 请求结构异常，已终止";
    let m = body["messages"].as_array().ok_or(bad)?;
    if m.len() != 2
        || !matches!(m[0]["role"].as_str(), Some("system" | "developer"))
        || m[1]["role"] != "user"
        || body["model"] != "anchor"
        || body["tools"].as_array().is_some_and(|t| !t.is_empty())
    {
        return Err(bad.into());
    }
    a.upstream(
        &content(&m[0]["content"]).ok_or(bad)?,
        &content(&m[1]["content"]).ok_or(bad)?,
        probe,
    )
}
pub fn turn(a: &ChatAdvisor, system: &str, user: &str, probe: bool) -> Result<String, String> {
    let server = TcpListener::bind("127.0.0.1:0").map_err(|_| "无法创建 DSH 本地连接")?;
    server
        .set_nonblocking(true)
        .map_err(|_| "本地连接初始化失败")?;
    let url = format!(
        "http://{}/v1",
        server.local_addr().map_err(|_| "无法取得本地地址")?
    );
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw).map_err(|_| "无法创建临时凭据")?;
    let token = raw.iter().map(|x| format!("{x:02x}")).collect::<String>();
    thread::scope(|scope| {
        let engine = scope.spawn(|| dsh::run(system, user, &url, &token));
        let mut failure = None;
        while !engine.is_finished() {
            let Ok((mut stream, _)) = server.accept() else {
                thread::sleep(Duration::from_millis(15));
                continue;
            };
            let Some(body) = read(&stream, &token) else {
                continue;
            };
            let response = match forward(a, body, probe) {
                Ok(text) => {
                    let chunk = json!({"id":"chatcmpl-anchor","object":"chat.completion.chunk","created":1,"model":"anchor","choices":[{"index":0,"delta":{"role":"assistant","content":text},"finish_reason":"stop"}]});
                    let sse = format!("data: {chunk}\n\ndata: [DONE]\n\n");
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{sse}",
                        sse.len()
                    )
                }
                Err(e) => {
                    failure = Some(e);
                    "HTTP/1.1 400 Bad Request\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
                        .into()
                }
            };
            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
            let _ = stream.write_all(response.as_bytes());
            break;
        }
        drop(server);
        let result = engine.join().map_err(|_| "DSH 意外退出")?;
        failure.map_or(result, Err)
    })
}
