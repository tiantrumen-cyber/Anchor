//! Read-only Herdr CLI integration. Only an explicit preview opens a terminal snapshot.
use crate::Anchor;
use eframe::egui::{ScrollArea, Ui};
use serde::Deserialize;
use std::{
    env,
    io::Read,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[derive(Deserialize, Debug)]
struct Pane {
    pane_id: String,
    #[serde(default)]
    workspace_id: String,
    #[serde(default)]
    tab_id: String,
    #[serde(default)]
    label: String,
    agent: Option<String>,
    agent_status: Option<String>,
    terminal_title_stripped: Option<String>,
    terminal_title: Option<String>,
}
impl Pane {
    fn caption(&self) -> String {
        let status = match self.agent_status.as_deref() {
            Some("working") => "工作中",
            Some("idle") => "空闲",
            Some("waiting") => "等待输入",
            Some("error") => "异常",
            Some(s) => s,
            None => "无状态",
        };
        redact(&format!(
            "{}   ·   本机 / {}   ·   {}   ·   {}",
            Some(self.label.as_str())
                .filter(|s| !s.trim().is_empty())
                .or_else(|| self
                    .terminal_title_stripped
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| self
                        .terminal_title
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())))
                .unwrap_or(&self.pane_id),
            self.pane_id,
            self.agent.as_deref().unwrap_or("终端"),
            status
        ))
    }
}
#[derive(Deserialize)]
struct Listing {
    result: Inventory,
}
#[derive(Deserialize)]
struct Inventory {
    panes: Vec<Pane>,
}
fn apply_tab_labels(panes: &mut [Pane], raw: &str) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return;
    };
    let Some(tabs) = value["result"]["tabs"].as_array() else {
        return;
    };
    let mut labels = std::collections::HashMap::new();
    for tab in tabs {
        let (Some(workspace), Some(id), Some(label)) = (
            tab["workspace_id"].as_str(),
            tab["tab_id"].as_str(),
            tab["label"].as_str(),
        ) else {
            continue;
        };
        if workspace.is_empty() || id.is_empty() || label.trim().is_empty() {
            continue;
        }
        labels
            .entry((workspace, id))
            .and_modify(|old: &mut Option<&str>| {
                if *old != Some(label.trim()) {
                    *old = None;
                }
            })
            .or_insert(Some(label.trim()));
    }
    for pane in panes {
        if let Some(Some(label)) = labels.get(&(pane.workspace_id.as_str(), pane.tab_id.as_str())) {
            pane.label = (*label).into();
        }
    }
}
enum Reply {
    List(String, Vec<Pane>),
    Preview(String, String),
}
type ResultMsg = Result<Reply, String>;
#[derive(Default)]
pub struct HerdrState {
    pending: Option<mpsc::Receiver<ResultMsg>>,
    status: String,
    panes: Vec<Pane>,
    preview: Option<(String, String)>,
}

// Never put raw command diagnostics or environment values in a dialog.
fn run(args: &[&str]) -> Result<String, String> {
    let exe = env::var_os("ANCHOR_HERDR_EXE")
        .or_else(|| env::var_os("HERDR_BIN_PATH"))
        .unwrap_or_else(|| "herdr".into());
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|_| "找不到 Herdr。请检查 PATH 或设置 ANCHOR_HERDR_EXE。")?;
    let output = child.stdout.take().unwrap();
    let reader = thread::spawn(move || {
        let mut buf = Vec::new();
        output
            .take(1024 * 1024 + 1)
            .read_to_end(&mut buf)
            .map(|_| buf)
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => {
                return Err("无法连接 Herdr 或面板已关闭。请启动 Herdr 并刷新列表。".into());
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(40)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Herdr 响应超时，请检查本地服务。".into());
            }
        }
    }
    let buf = reader
        .join()
        .ok()
        .and_then(Result::ok)
        .filter(|b| b.len() <= 1024 * 1024)
        .ok_or("Herdr 输出过长或读取失败。")?;
    String::from_utf8(buf).map_err(|_| "无法解析 Herdr 输出编码。".into())
}

fn discover() -> ResultMsg {
    let status: serde_json::Value = serde_json::from_str(&run(&["status", "--json"])?)
        .map_err(|_| "无法识别 Herdr 状态，请检查 CLI 版本。")?;
    let server = &status["server"];
    if server["running"] != true {
        return Err("Herdr 尚未运行。请先启动本地 Herdr，再刷新面板。".into());
    }
    let listing: Listing = serde_json::from_str(&run(&["pane", "list"])?)
        .map_err(|_| "无法识别面板列表，请检查 Herdr 版本。")?;
    let version = server["version"].as_str().unwrap_or_default();
    let mut panes = listing.result.panes;
    if let Ok(tabs) = run(&["tab", "list"]) {
        apply_tab_labels(&mut panes, &tabs);
    }
    Ok(Reply::List(
        format!(
            "Herdr {} 已连接，共 {} 个面板",
            redact(version),
            panes.len()
        ),
        panes,
    ))
}
fn redact(text: &str) -> String {
    text.lines()
        .map(|line| {
            let lower = line.to_ascii_lowercase();
            if [
                "tp-",
                "sk-",
                "bearer ",
                "api_key",
                "api-key",
                "apikey",
                "api key",
                "token",
                "password",
                "secret",
                "authorization",
                "cookie",
                "private key",
                "密钥",
                "令牌",
                "密码",
                "ghp_",
                "github_pat_",
                "akia",
            ]
            .iter()
            .any(|needle| lower.contains(needle))
            {
                "〔已隐藏可能包含凭据的行〕"
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl HerdrState {
    pub(crate) fn pane_label(&self, id: &str) -> Option<String> {
        self.panes
            .iter()
            .find(|p| p.pane_id == id)
            .map(|p| p.caption())
    }
    fn start(&mut self, ui: &Ui, id: Option<String>) {
        if self.pending.is_some() {
            return;
        }
        self.preview = None;
        if let Some(id) = &id {
            if id.starts_with('-') || !self.panes.iter().any(|p| p.pane_id == *id) {
                self.status = "面板不存在，请刷新列表。".into();
                return;
            }
        } else {
            self.panes.clear();
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ui.ctx().clone();
        thread::spawn(move || {
            let result = if let Some(id) = id {
                run(&[
                    "pane",
                    "read",
                    &id,
                    "--source",
                    "recent-unwrapped",
                    "--lines",
                    "40",
                    "--format",
                    "text",
                ])
                .map(|text| Reply::Preview(id, redact(&text)))
            } else {
                discover()
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub(crate) fn pick_local(
        &mut self,
        ui: &mut Ui,
        dest: Option<&crate::link::Target>,
    ) -> Option<String> {
        self.toolbar(ui);
        for pane in &self.panes {
            let selected = dest.is_some_and(|d| d.server.is_empty() && d.pane == pane.pane_id);
            if crate::theme::choice(ui, selected, pane.caption()).clicked() && !selected {
                return Some(pane.pane_id.clone());
            }
        }
        None
    }
    fn toolbar(&mut self, ui: &mut Ui) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(150))
                }
                result => {
                    self.pending = None;
                    match result {
                        Ok(Ok(Reply::List(status, panes))) => {
                            self.status = status;
                            self.panes = panes;
                        }
                        Ok(Ok(Reply::Preview(id, text))) => {
                            self.status = "已读取最近 40 行以内的输出，仅在本机显示。".into();
                            self.preview = Some((id, text));
                        }
                        Ok(Err(err)) => self.status = err,
                        Err(_) => self.status = "Herdr 读取中断，请重试。".into(),
                    }
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            crate::integrations::heading(ui, "本机 Herdr");
            if ui
                .add_enabled_ui(self.pending.is_none(), |ui| {
                    crate::dialogs::secondary(ui, "刷新面板")
                })
                .inner
            {
                self.start(ui, None);
            }
            if self.pending.is_some() {
                ui.spinner();
                crate::integrations::hint(ui, "正在读取…");
            }
        });
        if self.pending.is_none() && !self.status.is_empty() {
            let ok = self.status.contains("已连接") || self.preview.is_some();
            let message = if ok {
                self.status.clone()
            } else {
                format!("读取失败 · {}", self.status)
            };
            ui.label(eframe::egui::RichText::new(message).size(14.).color(if ok {
                crate::theme::TEAL
            } else {
                crate::theme::RUST
            }));
        }
    }
}

impl Anchor {
    pub(crate) fn work_bindings(&mut self, ui: &mut Ui, id: u64) {
        let Some(t) = self.board.tasks.iter().find(|t| t.id == id) else {
            return;
        };
        if self.draft.id != id {
            self.draft = t.clone();
        }
        self.timeline_ui(ui);
    }
    pub fn bind_ui(&mut self, ui: &mut Ui) {
        self.herdr.toolbar(ui);
        crate::integrations::hint(ui, "选择面板后保存关联。刷新仅获取面板信息。");
        for pane in &self.herdr.panes {
            let key = format!("herdr:{}", pane.pane_id);
            let selected = self.draft.session == key;
            if crate::theme::choice(ui, selected, pane.caption()).clicked() {
                self.draft.session = if selected { String::new() } else { key };
            }
        }
    }
    pub fn herdr_ui(&mut self, ui: &mut Ui) {
        use crate::{
            dialogs::{quiet, secondary},
            integrations::{heading, hint, rule},
            theme::{INK, PALE},
        };
        let state = &mut self.herdr;
        state.toolbar(ui);
        hint(
            ui,
            "刷新只获取面板信息。在工作页的「Codex 会话」中绑定面板后，可手动查看最近输出。",
        );
        let mut read = None;
        for pane in &state.panes {
            rule(ui);
            ui.label(
                eframe::egui::RichText::new(pane.caption())
                    .size(16.)
                    .color(INK)
                    .strong(),
            );
            for task in self.board.tasks.iter().filter(|t| {
                !t.done
                    && t.destination()
                        .is_some_and(|d| d.server.is_empty() && d.pane == pane.pane_id)
            }) {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled_ui(state.pending.is_none(), |ui| secondary(ui, "查看最近输出"))
                        .inner
                    {
                        read = Some(pane.pane_id.clone());
                    }
                    ui.label(&task.title);
                });
            }
        }
        if read.is_some() {
            state.start(ui, read);
        }
        if let Some((id, text)) = &state.preview {
            rule(ui);
            let clear = ui
                .horizontal_wrapped(|ui| {
                    heading(ui, format!("{id} · 最近输出"));
                    quiet(ui, "清除预览")
                })
                .inner;
            hint(ui, "仅在本机显示。部分敏感内容可能未被识别，分享前请检查。");
            eframe::egui::Frame::NONE
                .fill(PALE)
                .corner_radius(8)
                .inner_margin(12)
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("herdr-preview")
                        .max_height(220.)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            if text.trim().is_empty() {
                                hint(ui, "面板暂无输出");
                            } else {
                                ui.monospace(text);
                            }
                        });
                });
            if clear {
                state.preview = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_and_redact() {
        let listing:Listing=serde_json::from_str(r#"{"result":{"panes":[{"pane_id":"w2:p2","agent":"codex","agent_status":"idle"},{"pane_id":"w2:p3","agent":null}]}}"#).unwrap();
        assert!(listing.result.panes[0].caption().contains("空闲"));
        assert!(listing.result.panes[1].caption().contains("终端"));
        let clean =
            redact("中文\ntp-dummy\nsk-dummy\nAuthorization: Bearer dummy\nAPI_KEY=dummy\n完成");
        assert!(!clean.contains("dummy"));
        assert!(clean.starts_with("中文") && clean.ends_with("完成"));
    }
    #[test]
    fn tab_names_are_joined_by_workspace_and_tab_not_position() {
        let mut panes: Listing = serde_json::from_str(r#"{"result":{"panes":[{"pane_id":"w2:p1","workspace_id":"w2","tab_id":"t1","terminal_title":"旧标题"},{"pane_id":"w1:p1","workspace_id":"w1","tab_id":"t1"},{"pane_id":"w3:p1","workspace_id":"w3","tab_id":"t1"},{"pane_id":"w4:p1","workspace_id":"w4","tab_id":"missing","terminal_title":"回退标题"}]}}"#).unwrap();
        apply_tab_labels(
            &mut panes.result.panes,
            r#"{"result":{"tabs":[{"workspace_id":"w1","tab_id":"t1","label":"主控"},{"workspace_id":"w3","tab_id":"t1","label":"主控"},{"workspace_id":"w2","tab_id":"t1","label":"开发"},{"workspace_id":"wrong","tab_id":"missing","label":"不能匹配"}]}}"#,
        );
        assert!(
            panes.result.panes[0]
                .caption()
                .contains("开发   ·   本机 / w2:p1")
        );
        assert!(
            panes.result.panes[1]
                .caption()
                .contains("主控   ·   本机 / w1:p1")
        );
        assert!(
            panes.result.panes[2]
                .caption()
                .contains("主控   ·   本机 / w3:p1")
        );
        assert!(panes.result.panes[3].caption().contains("回退标题"));
        apply_tab_labels(&mut panes.result.panes, "not-json");
        assert_eq!(panes.result.panes[0].label, "开发");
    }
    #[test]
    #[ignore = "requires a running local Herdr server; reads metadata only"]
    fn local_metadata() {
        let Reply::List(_, panes) = discover().unwrap() else {
            panic!()
        };
        assert!(panes.iter().all(|p| !p.pane_id.is_empty()));
    }
}
