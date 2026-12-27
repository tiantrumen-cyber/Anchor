use super::*;
use serde_json::{Value, json};
type Entry = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);
const PRESETS: &[Entry] = &[
    ("仅本地计划", "", "", "", ""),
    (
        "小米 MiMo · Token Plan 中国",
        "https://token-plan-cn.xiaomimimo.com/v1/chat/completions",
        "mimo-v2.6-pro",
        "chat",
        "MIMO_TOKEN_PLAN_KEY",
    ),
    (
        "小米 MiMo · 按量付费",
        "https://api.xiaomimimo.com/v1/chat/completions",
        "mimo-v2.6-pro",
        "chat",
        "MIMO_API_KEY",
    ),
    (
        "DeepSeek",
        "https://api.deepseek.com/chat/completions",
        "deepseek-flash",
        "chat",
        "DEEPSEEK_API_KEY",
    ),
    (
        "OpenAI",
        "https://api.openai.com/v1/chat/completions",
        "gpt-4.1-mini",
        "chat",
        "OPENAI_API_KEY",
    ),
    (
        "Anthropic · Claude",
        "https://api.anthropic.com/v1/messages",
        "claude-haiku-4-5",
        "messages",
        "ANTHROPIC_API_KEY",
    ),
    (
        "Google · Gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
        "gemini-2.5-flash",
        "chat",
        "GEMINI_API_KEY",
    ),
    (
        "阿里云百炼 · 通义千问",
        "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions",
        "qwen-plus",
        "chat",
        "DASHSCOPE_API_KEY",
    ),
    (
        "月之暗面 · Kimi",
        "https://api.moonshot.cn/v1/chat/completions",
        "kimi-k2.5",
        "chat",
        "MOONSHOT_API_KEY",
    ),
    (
        "智谱 GLM",
        "https://open.bigmodel.cn/api/paas/v4/chat/completions",
        "glm-4.7",
        "chat",
        "ZHIPU_API_KEY",
    ),
    (
        "OpenRouter",
        "https://openrouter.ai/api/v1/chat/completions",
        "openai/gpt-4.1-mini",
        "chat",
        "OPENROUTER_API_KEY",
    ),
    (
        "Ollama · 本机",
        "http://127.0.0.1:11434/v1/chat/completions",
        "qwen3:8b",
        "chat",
        "",
    ),
    ("自定义 · OpenAI 兼容", "", "", "chat", ""),
    ("自定义 · Anthropic 兼容", "", "", "messages", ""),
];
fn preset(c: &Config) -> usize {
    PRESETS
        .iter()
        .position(|p| p.0 == c.provider)
        .or_else(|| PRESETS.iter().position(|p| p.1 == c.endpoint))
        .unwrap_or(PRESETS.len() - 2)
}
pub(crate) fn select(c: &mut Config, id: usize) {
    let p = PRESETS[id];
    c.provider = p.0.into();
    c.endpoint = p.1.into();
    c.model = p.2.into();
    c.protocol = p.3.into();
}
fn validate(endpoint: &str) -> Result<reqwest::Url, String> {
    let u = reqwest::Url::parse(endpoint).map_err(|_| "请填写完整接口地址".to_string())?;
    if !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return Err("地址中不能包含账号、密钥、查询参数或片段".into());
    }
    if u.scheme() != "https"
        && !(u.scheme() == "http"
            && matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
    {
        return Err("远程服务必须使用 HTTPS".into());
    }
    Ok(u)
}
pub struct ChatAdvisor {
    config: Config,
    key: String,
}
impl ChatAdvisor {
    pub fn new(c: &Config, input: &str) -> Self {
        let mut key = input.trim().to_string();
        if key.is_empty() {
            key = credentials::read(&c.endpoint)
                .or_else(|| {
                    PRESETS
                        .iter()
                        .find(|p| p.1 == c.endpoint && !p.4.is_empty())
                        .and_then(|p| std::env::var(p.4).ok())
                })
                .unwrap_or_default();
        }
        Self {
            config: c.clone(),
            key,
        }
    }
    pub(crate) fn request(&self, system: &str, user: &str, probe: bool) -> Result<String, String> {
        crate::relay::turn(self, system, user, probe)
    }
    pub(crate) fn upstream(&self, system: &str, user: &str, probe: bool) -> Result<String, String> {
        let c = &self.config;
        let u = validate(&c.endpoint)?;
        if c.model.trim().is_empty() {
            return Err("请选择或输入模型名称".into());
        }
        if self.key.is_empty() && u.scheme() == "https" {
            return Err("请先填写这个服务的 API 密钥，或配置对应环境变量".into());
        }
        let claude = c.protocol == "messages";
        let mut body = if claude {
            json!({"model":c.model,"system":system,"max_tokens":if probe{64}else{2048},"messages":[{"role":"user","content":user}]})
        } else {
            json!({"model":c.model,"messages":[{"role":"system","content":system},{"role":"user","content":user}]})
        };
        if u.host_str().is_some_and(|h| h.ends_with(".xiaomimimo.com")) {
            body["thinking"] = json!({"type":"disabled"});
            if probe {
                body["max_tokens"] = json!(80);
            }
        }
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(if probe { 40 } else { 100 }))
            .build()
            .map_err(|_| "无法创建网络客户端")?;
        let mut req = client.post(u).json(&body);
        if claude {
            req = req
                .header("anthropic-version", "2023-06-01")
                .header("x-api-key", &self.key)
        } else if !self.key.is_empty() {
            req = req.bearer_auth(&self.key)
        }
        let response = req.send().map_err(|e| {
            if e.is_timeout() {
                "连接超时，请检查网络或代理"
            } else {
                "请求失败，请检查地址、网络代理或 TLS 证书"
            }
        })?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!(
                "HTTP {} · {}",
                status.as_u16(),
                match status.as_u16() {
                    401 | 403 => "请核对密钥、套餐和服务区域",
                    404 => "请核对完整接口路径和模型",
                    429 => "触发限流或额度不足",
                    400 | 422 => "请核对模型名称及接口协议",
                    _ => "服务暂不可用，请稍后重试",
                }
            ));
        }
        let v: Value = response.json().map_err(|_| "接口没有返回有效 JSON")?;
        let text = if claude {
            v["content"]
                .as_array()
                .and_then(|a| a.iter().find_map(|x| x["text"].as_str()))
        } else {
            v["choices"][0]["message"]["content"].as_str()
        };
        text.map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_owned())
            .ok_or_else(|| "没有收到文本，请核对服务协议和模型".into())
    }
    fn probe(&self) -> Result<String, String> {
        self.request("这是一次连接检查。", "请只回复 Anchor OK。", true)
            .map(|_| format!("连接成功 · {}", self.config.model))
    }
}
impl Advisor for ChatAdvisor {
    fn suggest(&self, b: &Board, question: &str) -> Result<String, String> {
        let mut summary = format!("偏好：{}\n当前重点编号：{}\n", b.memory, b.current);
        for t in b.tasks.iter().filter(|t| !t.done) {
            summary.push_str(&format!(
                "{} {} / {}，今日={}，{}，{}，下一步 {}\n",
                t.id, t.project, t.title, t.today, t.status, t.why, t.next
            ))
        }
        self.request("你是 Anchor 工作参谋。结合工作摘要回答。建议一个当前行动、原因、停止条件和可以延后的事。模糊需求先提一个关键问题，逐步规划。超过四项提醒。不要声称已执行操作或改变进度。简洁中文纯文本。",&format!("工作摘要：{summary}\n问题：{question}"),false)
    }
}
#[derive(Default)]
pub struct Connection {
    key: String,
    result: String,
    rx: Option<mpsc::Receiver<Result<String, String>>>,
    forget: bool,
}
impl Anchor {
    pub fn provider_settings(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        let state = &mut self.connection;
        let mut i = preset(s);
        let previous = i;
        ui.horizontal_wrapped(|ui| {
            for (j, p) in PRESETS.iter().enumerate() {
                ui.selectable_value(&mut i, j, p.0);
            }
        });
        ui.separator();
        if previous != i {
            select(s, i);
            *state = Connection::default()
        }
        if i == 0 {
            ui.label("仅整理本地计划，不会发送工作数据。");
            return;
        }
        let p = PRESETS[i];
        if p.1.is_empty() {
            if ui
                .add(
                    TextEdit::singleline(&mut s.endpoint)
                        .desired_width(f32::INFINITY)
                        .hint_text("完整请求地址，含接口路径"),
                )
                .changed()
            {
                *state = Connection::default()
            }
        } else {
            ui.small(p.1);
        }
        ui.horizontal(|ui| {
            ui.label("模型名称");
            if ui
                .add(TextEdit::singleline(&mut s.model).desired_width(350.))
                .changed()
            {
                state.result.clear();
                state.rx = None;
            }
        });
        let saved = credentials::read(&s.endpoint).is_some();
        ui.horizontal(|ui| {
            ui.label("API 密钥");
            if ui
                .add(
                    TextEdit::singleline(&mut state.key)
                        .password(true)
                        .desired_width(350.)
                        .hint_text(if saved {
                            "已保存在系统凭据中，输入可替换"
                        } else {
                            "输入密钥，仅保存到 Windows 凭据管理器"
                        }),
                )
                .changed()
            {
                state.rx = None;
                state.result.clear();
                state.forget = false;
            }
            if saved
                && ui
                    .button(if state.forget {
                        "取消移除"
                    } else {
                        "移除密钥"
                    })
                    .clicked()
            {
                state.forget = !state.forget;
                state.key.clear();
            }
        });
        if state.forget {
            ui.label("保存设置后会移除此地址的密钥。");
        }
        if let Some(rx) = &state.rx {
            if let Ok(res) = rx.try_recv() {
                state.result = res.unwrap_or_else(|e| e);
                state.rx = None
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(state.rx.is_none() && !state.forget, Button::new("测试连接"))
                .clicked()
            {
                let a = ChatAdvisor::new(s, &state.key);
                let (tx, rx) = mpsc::channel();
                state.rx = Some(rx);
                state.result.clear();
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = tx.send(a.probe());
                    ctx.request_repaint()
                });
            }
            if state.rx.is_some() {
                ui.spinner();
            } else if !state.result.is_empty() {
                ui.label(&state.result);
            } else {
                ui.small("只发送一句连接检查，不包含任务。");
            }
        });
        ui.small("添加工作会发送原话和偏好。单项讨论只用该工作，调整安排会发送未完成工作摘要。");
    }
    pub fn persist_provider(&mut self, c: &Config) -> Result<(), String> {
        if preset(c) == 0 {
            return Ok(());
        }
        validate(&c.endpoint)?;
        if c.model.trim().is_empty() {
            return Err("请填写模型名称".into());
        }
        let state = &mut self.connection;
        if state.forget {
            credentials::remove(&c.endpoint)?
        } else if !state.key.trim().is_empty() {
            credentials::write(&c.endpoint, state.key.trim())?
        }
        *state = Connection::default();
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_are_distinct() {
        let mut c = Config::default();
        for i in 0..PRESETS.len() {
            select(&mut c, i);
            assert_eq!(preset(&c), i);
            if !c.endpoint.is_empty() {
                validate(&c.endpoint).unwrap();
            }
        }
        assert!(validate("http://example.com").is_err());
        assert!(validate("https://example.com?key=x").is_err());
    }
    #[test]
    #[ignore]
    fn live_mimo() {
        let mut c = Config::default();
        select(&mut c, 1);
        assert_eq!(
            c.endpoint,
            "https://token-plan-cn.xiaomimimo.com/v1/chat/completions"
        );
        let a = ChatAdvisor::new(&c, "");
        assert!(!a.key.is_empty(), "请先为指定的 MiMo 服务配置凭据");
        let answer = a
            .suggest(
                &Board::default(),
                "虚构任务：整理会议笔记。只回复一句不超过30字的行动建议。",
            )
            .unwrap();
        assert!(!answer.is_empty());
        println!("MiMo OK, {} chars", answer.chars().count());
        let task = integrations::decompose(
            &a,
            &Board::default(),
            "虚构练习：为下一次会议整理一页纪要，包含待确认事项。",
        )
        .unwrap();
        assert!(!task.steps.is_empty());
        println!("MiMo draft OK: {} steps", task.steps.len());
    }
}
#[cfg(test)]
mod protocol_tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    fn mock(claude: bool) -> ChatAdvisor {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/api", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = vec![0; 1048576];
            let mut used = 0;
            let payload = loop {
                let n = s.read(&mut buf[used..]).unwrap();
                assert!(n > 0);
                used += n;
                let raw = String::from_utf8_lossy(&buf[..used]);
                if let Some((headers, body)) = raw.split_once("\r\n\r\n") {
                    if let Ok(v) = serde_json::from_str::<Value>(body) {
                        if claude {
                            assert!(headers.to_lowercase().contains("x-api-key: fake"));
                            assert!(v.get("system").is_some());
                        } else {
                            assert!(
                                headers
                                    .to_lowercase()
                                    .contains("authorization: bearer fake")
                            );
                            assert_eq!(v["messages"][0]["role"], "system");
                        }
                        break v;
                    }
                }
            };
            assert_eq!(payload["model"], "mock");
            let draft=json!({"title":"核对数据","why":"问过进展","project":"性能","next":"读取日志","steps":["汇总数据","核对版本"],"later":["并发"]}).to_string();
            let response = if claude {
                json!({"content":[{"type":"text","text":draft}]})
            } else {
                json!({"choices":[{"message":{"content":draft}}]})
            }
            .to_string();
            write!(s,"HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\nContent-Type: application/json\r\n\r\n{}",response.len(),response).unwrap();
        });
        ChatAdvisor::new(
            &Config {
                endpoint: url,
                protocol: if claude {
                    "messages".into()
                } else {
                    "chat".into()
                },
                model: "mock".into(),
                ..Default::default()
            },
            "fake",
        )
    }
    #[test]
    fn both_protocols_to_draft() {
        for anthropic in [true, false] {
            let task =
                integrations::decompose(&mock(anthropic), &Board::default(), "虚构目标").unwrap();
            assert_eq!(task.steps.len(), 2);
            assert_eq!(task.id, 0);
            assert_eq!(task.later[0], "并发");
        }
    }
}
