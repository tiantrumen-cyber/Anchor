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
            json!({"model":c.model,"system":system,"max_tokens":if probe{64}else{4096},"messages":[{"role":"user","content":user}]})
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
    open: Option<&'static str>,
    failed: bool,
}
impl Connection {
    pub(crate) fn has_unsaved(&self) -> bool {
        !self.key.trim().is_empty() || self.forget
    }
}
#[cfg(feature = "qa")]
impl Connection {
    pub(crate) fn preview_options(&mut self) {
        self.open = Some("服务商");
    }
}
fn option_row(ui: &mut Ui, title: &str, selected: bool, expanded: Option<bool>) -> Response {
    use crate::theme::{INK, MUTED, PALE, TEAL, TINT, WHITE};
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, title));
    let p = ui.painter();
    let bg = if selected || r.is_pointer_button_down_on() {
        TINT
    } else if r.hovered() {
        PALE
    } else {
        WHITE
    };
    let radius = if expanded.is_some() { 20 } else { 14 };
    p.rect_filled(rect, radius, bg);
    {
        let focused = r.has_focus() || expanded == Some(true);
        if expanded.is_some() || focused {
            p.rect_stroke(
                rect,
                radius,
                Stroke::new(
                    if focused { 1.7_f32 } else { 1_f32 },
                    if focused {
                        TEAL
                    } else if r.hovered() {
                        MUTED
                    } else {
                        crate::theme::EDGE
                    },
                ),
                StrokeKind::Inside,
            );
        }
    }
    let icon = rect.right_center() - vec2(21., 0.);
    let style = if selected {
        FontId::new(15., FontFamily::Name("Bold".into()))
    } else {
        FontId::proportional(16.)
    };
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(title.into(), style, INK);
    job.wrap.max_rows = 1;
    job.wrap.max_width = (rect.width() - 49.).max(1.);
    job.wrap.break_anywhere = true;
    let g = p.layout_job(job);
    p.galley(
        pos2(rect.left() + 12., rect.center().y - g.size().y / 2.),
        g,
        INK,
    );
    let mark = if let Some(up) = expanded {
        let s = if up { -1. } else { 1. };
        vec![
            icon + vec2(-5., -2. * s),
            icon + vec2(0., 3. * s),
            icon + vec2(5., -2. * s),
        ]
    } else if selected {
        vec![
            icon + vec2(-6., 0.),
            icon + vec2(-2., 4.),
            icon + vec2(6., -5.),
        ]
    } else {
        vec![]
    };
    if !mark.is_empty() {
        p.add(Shape::line(mark, Stroke::new(1.8_f32, TEAL)));
    }
    if r.gained_focus() && !ui.clip_rect().contains_rect(rect) {
        r.scroll_to_me(Some(Align::Center));
    }
    r
}
fn chooser(
    ui: &mut Ui,
    name: &'static str,
    choices: &[&str],
    current: usize,
    open: &mut Option<&'static str>,
) -> Option<usize> {
    use crate::theme::{INK, LINE, WHITE};
    let mut picked = None;
    ui.push_id(name, |ui| {
        let head = ui
            .horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(112., 42.),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_width(112.);
                        ui.set_min_height(42.);
                        ui.label(RichText::new(name).size(15.).color(INK));
                    },
                );
                option_row(ui, choices[current], false, Some(*open == Some(name)))
            })
            .inner;
        if head.clicked() {
            *open = if *open == Some(name) {
                None
            } else {
                Some(name)
            };
        }
        if *open == Some(name) {
            ui.horizontal_top(|ui| {
                ui.add_space(112. + ui.spacing().item_spacing.x);
                ui.vertical(|ui| {
                    Frame::NONE
                        .fill(WHITE)
                        .stroke(Stroke::new(1_f32, LINE))
                        .corner_radius(20)
                        .inner_margin(6)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(6., 3.);
                            for (n, pair) in choices.chunks(2).enumerate() {
                                ui.columns(2, |cols| {
                                    for (j, label) in pair.iter().enumerate() {
                                        let i = n * 2 + j;
                                        let r = cols[j]
                                            .push_id(i, |ui| {
                                                option_row(ui, label, i == current, None)
                                            })
                                            .inner;
                                        if r.clicked() {
                                            picked = Some(i);
                                        }
                                    }
                                });
                            }
                        });
                });
            });
            if picked.is_some() || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                *open = None;
                head.request_focus();
                head.scroll_to_me(None);
            }
        }
    });
    picked.filter(|&n| n != current)
}
impl Anchor {
    pub fn provider_settings(&mut self, ui: &mut Ui) {
        use crate::{
            dialogs::{labeled_field, password_field, quiet, secondary},
            theme::{INK, MUTED, RUST, TEAL},
        };
        let s = &mut self.settings;
        let state = &mut self.connection;
        let mut i = preset(s);
        ui.label(
            RichText::new("模型连接")
                .font(FontId::new(18., FontFamily::Name("Bold".into())))
                .color(INK),
        );
        let names: Vec<_> = PRESETS.iter().map(|p| p.0).collect();
        if let Some(chosen) = chooser(ui, "服务商", &names, i, &mut state.open) {
            select(s, chosen);
            i = chosen;
            *state = Connection::default();
        }
        if i == 0 {
            ui.label(
                RichText::new("本地计划可直接使用。选择模型服务后，即可讨论和拆解工作。")
                    .size(14.)
                    .color(MUTED),
            );
            return;
        }
        let messages = s.protocol == "messages";
        if let Some(protocol) = chooser(
            ui,
            "接口协议",
            &["OpenAI · Chat Completions", "Anthropic · Messages"],
            usize::from(messages),
            &mut state.open,
        ) {
            s.protocol = if protocol == 1 { "messages" } else { "chat" }.into();
            if PRESETS[i].1.is_empty() {
                s.provider = PRESETS[PRESETS.len() - 2 + protocol].0.into();
            }
            state.result.clear();
            state.rx = None;
        }
        if labeled_field(ui, "接口地址", &mut s.endpoint, "完整请求地址，含接口路径").changed()
        {
            s.provider = PRESETS[PRESETS.len() - 2 + usize::from(s.protocol == "messages")]
                .0
                .into();
            *state = Connection::default();
        }
        if labeled_field(ui, "模型名称", &mut s.model, "填写服务商提供的模型标识").changed()
        {
            state.result.clear();
            state.rx = None;
        }
        let saved = !(cfg!(feature = "qa") && std::env::var_os("ANCHOR_QA").is_some())
            && !s.endpoint.trim().is_empty()
            && credentials::read(&s.endpoint).is_some();
        if password_field(
            ui,
            "API 密钥",
            &mut state.key,
            if saved {
                "已保存在系统凭据中，输入可替换"
            } else if s.endpoint.starts_with("http://") {
                "本机服务可留空"
            } else {
                "保存在 Windows 凭据管理器中"
            },
        )
        .changed()
        {
            state.rx = None;
            state.result.clear();
            state.forget = false;
        }
        if let Some(rx) = &state.rx {
            let answer = match rx.try_recv() {
                Ok(answer) => Some(answer),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("连接检查已中断，请重试。".to_owned()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some(answer) = answer {
                state.failed = answer.is_err();
                state.result = answer.unwrap_or_else(|e| format!("连接失败 · {e}"));
                state.rx = None;
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_space(112. + ui.spacing().item_spacing.x);
            if ui
                .add_enabled_ui(state.rx.is_none() && !state.forget, |ui| {
                    secondary(ui, "测试连接")
                })
                .inner
            {
                let a = ChatAdvisor::new(s, &state.key);
                let (tx, rx) = mpsc::channel();
                state.rx = Some(rx);
                state.result.clear();
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = tx.send(a.probe());
                    ctx.request_repaint();
                });
            }
            if saved
                && quiet(
                    ui,
                    if state.forget {
                        "取消移除"
                    } else {
                        "移除密钥"
                    },
                )
            {
                state.forget = !state.forget;
                state.key.clear();
                state.rx = None;
                state.result.clear();
            }
            if state.rx.is_some() {
                ui.spinner();
            }
            let (text, tone) = if state.forget {
                ("保存设置后会移除此地址的密钥。", RUST)
            } else if state.rx.is_some() {
                ("正在检查连接…", MUTED)
            } else if !state.result.is_empty() {
                (
                    state.result.as_str(),
                    if state.failed { RUST } else { TEAL },
                )
            } else {
                ("仅发送连接检查，不包含工作数据。", MUTED)
            };
            ui.label(RichText::new(text).size(14.).color(tone));
        });
        ui.add_space(6.);
        ui.label(
            RichText::new(
                "手动创建工作不会自动发送内容。主动请求审查或讨论时才发送相关工作与偏好。",
            )
            .size(14.)
            .color(MUTED),
        );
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
    fn chooser_opens_selects_and_closes_in_place() {
        use eframe::egui::Event;
        let ctx = Context::default();
        crate::theme::install(&ctx, FontDefinitions::default());
        let mut open = None;
        let mut picked = None;
        let mut frame = |events: Vec<Event>| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(780., 400.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        if let Some(n) =
                            chooser(ui, "接口协议", &["第一个", "第二个"], 0, &mut open)
                        {
                            picked = Some(n);
                        }
                    });
                },
            );
            (open, picked)
        };
        let click = |pos: Pos2| {
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ]
        };
        frame(vec![]);
        assert_eq!(frame(click(pos2(280., 30.))), (Some("接口协议"), None));
        frame(vec![]);
        assert_eq!(frame(click(pos2(575., 85.))), (None, Some(1)));
    }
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
        mock_for(claude, false)
    }
    fn mock_for(claude: bool, scan: bool) -> ChatAdvisor {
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
                        if scan {
                            assert!(
                                !body.contains("PRIVATE_CONTEXT") && !body.contains("PRIVATE_PANE")
                            );
                            assert!(body.contains("阅读新接口约定"));
                        } else if claude {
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
            if !scan {
                let sent = payload.to_string();
                for fact in ["已有补丁A17", "优先实机复测", "周五前汇报", "虚构目标"]
                {
                    assert!(sent.contains(fact), "missing planning input {fact}");
                }
            }
            let draft=json!({"title":"核对数据","why":"问过进展","project":"性能","next":"读取日志","steps":["汇总数据","核对版本"],"later":["并发"]}).to_string();
            let draft = if scan {
                json!({"candidates":[{"task":77,"step":1,"action":"","outcome":"变更对照表","basis":"以现有规范为准，列出差异后停止"}]}).to_string()
            } else {
                draft
            };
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
    fn home_scan_through_dsh_keeps_the_original_step_and_order() {
        use crate::{
            model::{Step, Task},
            opportunities::Discovery,
        };
        let b = Board {
            tasks: vec![Task {
                id: 77,
                title: "接口评审".into(),
                session: "PRIVATE_PANE".into(),
                context: vec![("PRIVATE_CONTEXT".into(), "不要发送".into())],
                steps: vec![
                    Step {
                        text: "我来确认".into(),
                        ..Default::default()
                    },
                    Step {
                        text: "阅读新接口约定".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut d = Discovery::default();
        assert!(d.list(&b).is_empty());
        let c = mock_for(false, true).config;
        d.start(&eframe::egui::Context::default(), &b, &c);
        let started = std::time::Instant::now();
        while d.busy() && started.elapsed() < Duration::from_secs(35) {
            d.update(&b);
            std::thread::sleep(Duration::from_millis(25));
        }
        let rows = d.list(&b);
        assert_eq!(rows.len(), 1, "{}", d.message);
        assert_eq!(rows[0].step, Some(1));
        assert_eq!(rows[0].action, "阅读新接口约定");
        assert_eq!(rows[0].outcome, "变更对照表");
        assert!(b.tasks[0].execution.step().is_none());
    }
    #[test]
    fn both_protocols_to_draft() {
        for anthropic in [true, false] {
            let task = integrations::plan_with_context(
                &mock(anthropic),
                &Board {
                    memory: "周五前汇报".into(),
                    ..Default::default()
                },
                "虚构目标",
                "优先实机复测",
                "已有补丁A17",
            )
            .unwrap();
            assert_eq!(task.steps.len(), 2);
            assert_eq!(task.id, 0);
            assert_eq!(task.later[0], "并发");
        }
    }
}
