//! SSH jobs stay off the frame thread. Only explicitly added aliases are polled.
use crate::theme::{INK, RUST, TEAL};
use crate::{
    Action, Anchor,
    dialogs::{labeled_field, primary, quiet, secondary},
    link::Target,
    model::Task,
    remote::{self, Pane},
    services::Update,
};
use eframe::egui::{Context, Ui};
use std::{
    collections::HashMap,
    sync::mpsc,
    time::{Duration, Instant},
};

enum Job {
    List,
    Deploy,
    Poll(Vec<(String, u32)>),
}
enum Reply {
    Panes(Vec<Pane>),
    Deployed(String),
    Reports(Vec<Update>),
}
type Channel = mpsc::Receiver<Result<Reply, String>>;
#[derive(Default)]
struct Host {
    command: Option<Channel>,
    poll: Option<Channel>,
    checked: Option<Instant>,
    panes: Vec<Pane>,
    message: String,
    problem: String,
}
#[derive(Default)]
pub(crate) struct Connections {
    alias: String,
    note: String,
    hosts: HashMap<String, Host>,
    pub mismatch: HashMap<u64, String>,
}
impl Connections {
    pub(crate) fn has_unsaved_alias(&self) -> bool {
        !self.alias.trim().is_empty()
    }
    pub(crate) fn discard_alias(&mut self) {
        self.alias.clear();
        self.note.clear();
    }
}
fn spawn(ctx: &Context, alias: &str, job: Job) -> Channel {
    let (tx, rx) = mpsc::channel();
    let alias = alias.to_string();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let answer = match job {
            Job::List => remote::list(&alias).map(Reply::Panes),
            Job::Deploy => remote::deploy(&alias).map(Reply::Deployed),
            Job::Poll(runs) => remote::poll_since(&alias, &runs).map(Reply::Reports),
        };
        let _ = tx.send(answer);
        ctx.request_repaint();
    });
    rx
}
fn response(channel: &mut Option<Channel>) -> Option<Result<Reply, String>> {
    let reply = match channel.as_ref()?.try_recv() {
        Ok(value) => value,
        Err(mpsc::TryRecvError::Empty) => return None,
        Err(_) => Err("连接已中断，请重试。".into()),
    };
    *channel = None;
    Some(reply)
}
impl Connections {
    pub fn planning_panes(
        &mut self,
        ui: &mut Ui,
        servers: &[String],
        selected: &mut Option<(String, Pane)>,
    ) {
        if servers.is_empty() {
            ui.label("请先在设置的远程连接中添加服务器，也可以直接规划。");
        }
        for alias in servers {
            let first = !self.hosts.contains_key(alias);
            let h = self.hosts.entry(alias.clone()).or_default();
            ui.push_id(alias, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(alias);
                    if h.command.is_some() {
                        ui.spinner();
                    } else if first
                        || (h.message.is_empty() && h.panes.is_empty())
                        || quiet(ui, "刷新面板")
                    {
                        h.command = Some(spawn(ui.ctx(), alias, Job::List));
                    }
                });
                if h.panes.is_empty() {
                    ui.label(&h.message);
                }
                if let Some((server, previous)) = selected.as_ref()
                    && server == alias
                    && h.command.is_none()
                    && !h.panes.iter().any(|p| {
                        p.id == previous.id
                            && p.terminal_id == previous.terminal_id
                            && p.agent.eq_ignore_ascii_case("codex")
                            && matches!(p.status.as_str(), "idle" | "done")
                    })
                {
                    ui.colored_label(RUST, "所选面板已变化或正在忙，请刷新后重新选择。");
                }
                for p in h
                    .panes
                    .iter()
                    .filter(|p| p.agent.eq_ignore_ascii_case("codex"))
                {
                    let ready =
                        !p.terminal_id.is_empty() && matches!(p.status.as_str(), "idle" | "done");
                    let mut name = p.name().to_owned();
                    if h.panes.iter().filter(|x| x.name() == p.name()).count() > 1 {
                        name.push_str(&format!(" ({})", p.id));
                    }
                    if !ready {
                        name.push_str(" · 暂不可询问");
                    }
                    let active = selected.as_ref().is_some_and(|(s, v)| {
                        s == alias && v.id == p.id && v.terminal_id == p.terminal_id
                    });
                    if ui
                        .add_enabled(ready, eframe::egui::SelectableLabel::new(active, name))
                        .clicked()
                    {
                        *selected = Some((alias.clone(), p.clone()));
                    }
                }
            });
        }
    }

    pub fn refresh(&mut self) {
        for host in self.hosts.values_mut() {
            host.checked = None;
        }
    }
}

impl Anchor {
    pub fn pump_remote(&mut self, ctx: &Context) {
        let mut arrivals = vec![];
        for alias in &self.config.servers {
            let host = self.remote.hosts.entry(alias.clone()).or_default();
            if let Some(answer) = response(&mut host.command) {
                match answer {
                    Ok(Reply::Panes(panes)) => {
                        host.message = format!("已连接 · {} 个面板", panes.len());
                        host.panes = panes;
                    }
                    Ok(Reply::Deployed(msg)) => {
                        host.message = format!("{msg} 请在新开的 Codex 会话中使用。")
                    }
                    Err(e) => {
                        host.message = e;
                        host.panes.clear();
                    }
                    _ => {}
                }
            }
            if let Some(result) = response(&mut host.poll) {
                match result {
                    Ok(Reply::Reports(rows)) => {
                        host.problem.clear();
                        arrivals.push((alias.clone(), rows));
                    }
                    Err(e) => host.problem = e,
                    _ => {}
                }
            }
            if host.poll.is_some()
                || host.command.is_some()
                || host
                    .checked
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(15))
            {
                continue;
            }
            let runs = self
                .board
                .tasks
                .iter()
                .filter(|t| t.wants_remote(alias))
                .map(|t| (t.execution.run().to_string(), t.execution.sequence()))
                .collect::<Vec<_>>();
            if !runs.is_empty() {
                host.checked = Some(Instant::now());
                host.poll = Some(spawn(ctx, alias, Job::Poll(runs)));
            }
        }
        for (alias, rows) in arrivals {
            self.route_from(&alias, rows);
        }
        self.remote.mismatch.retain(|id, run| {
            self.board
                .tasks
                .iter()
                .any(|t| t.id == *id && t.execution.run() == run)
        });
    }
    fn save_servers(&mut self, servers: Vec<String>) -> bool {
        let mut c = self.config.clone();
        c.servers = servers.clone();
        if !self.save_config(c) {
            return false;
        }
        self.settings.servers = servers;
        true
    }
    pub fn remote_settings(&mut self, ui: &mut Ui) {
        use crate::integrations::{heading, hint, rule};
        heading(ui, "添加 Herdr 服务器");
        hint(
            ui,
            "使用本机可免交互登录的 SSH 别名。服务器需安装 Python 3 和 Herdr。",
        );
        let response = labeled_field(ui, "SSH 主机别名", &mut self.remote.alias, "例如 gpu-lab");
        if response.changed() {
            self.remote.note.clear();
        }
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(eframe::egui::Key::Enter));
        let add = ui
            .horizontal_wrapped(|ui| {
                ui.add_space(124.);
                let add = primary(ui, "添加并检查连接");
                hint(ui, "仅检查面板信息，不读取终端内容。");
                add
            })
            .inner;
        if add || enter {
            let alias = self.remote.alias.trim().to_string();
            let mut servers = self.config.servers.clone();
            if !remote::valid_alias(&alias) {
                self.remote.note = "别名无效，请勿输入 ssh 命令、密码或端口。".into();
            } else if servers.iter().any(|s| s.eq_ignore_ascii_case(&alias)) {
                self.remote.note = "这台服务器已添加，可以在下方重新检查。".into();
            } else {
                servers.push(alias.clone());
                if self.save_servers(servers) {
                    self.remote.alias.clear();
                    self.remote.note.clear();
                    self.remote.hosts.entry(alias.clone()).or_default().command =
                        Some(spawn(ui.ctx(), &alias, Job::List));
                }
            }
        }
        if !self.remote.note.is_empty() {
            ui.colored_label(RUST, &self.remote.note);
        }
        if !self.config.servers.is_empty() {
            rule(ui);
            heading(ui, "已添加的服务器");
            hint(
                ui,
                "部署时会备份已有 Skill。移除连接只停止同步，远端文件会保留。",
            );
        }
        for alias in self.config.servers.clone() {
            let host = self.remote.hosts.entry(alias.clone()).or_default();
            let mut remove = false;
            ui.push_id(&alias, |ui| {
                eframe::egui::Frame::new()
                    .fill(crate::theme::PALE)
                    .corner_radius(14)
                    .inner_margin(14)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                eframe::egui::RichText::new(&alias)
                                    .size(16.)
                                    .color(INK)
                                    .strong(),
                            );
                            if host.command.is_some() {
                                ui.spinner();
                                hint(ui, "正在等待服务器响应…");
                            } else {
                                if secondary(ui, "检查连接") {
                                    host.command = Some(spawn(ui.ctx(), &alias, Job::List));
                                }
                                if secondary(ui, "部署或更新 Skill") {
                                    host.command = Some(spawn(ui.ctx(), &alias, Job::Deploy));
                                }
                                remove = quiet(ui, "移除连接");
                            }
                        });
                        if host.command.is_none() && !host.message.is_empty() {
                            if host.message.starts_with("已连接")
                                || host.message.starts_with("已部署")
                            {
                                ui.colored_label(TEAL, &host.message);
                            } else {
                                ui.colored_label(RUST, format!("未完成 · {}", host.message));
                            }
                        }
                        if !host.problem.is_empty() {
                            ui.colored_label(RUST, format!("同步失败 · {}", host.problem));
                        }
                    });
            });
            if remove {
                if self
                    .board
                    .tasks
                    .iter()
                    .any(|t| !t.done && t.destination().is_some_and(|d| d.server == alias))
                {
                    host.message = "请先在关联的工作页解除会话绑定。".into();
                } else {
                    let mut servers = self.config.servers.clone();
                    servers.retain(|s| s != &alias);
                    if self.save_servers(servers) {
                        self.remote.hosts.remove(&alias);
                    }
                }
            }
        }
        rule(ui);
        heading(ui, "首次连接后");
        hint(ui, "在服务器上部署 Skill，再新开 Codex 会话。");
        hint(
            ui,
            "从工作页的「Codex 会话」选择面板，粘贴步骤指令。收到汇报后，由你验收结果。",
        );
    }
    pub fn work_connection(&mut self, ui: &mut Ui, t: &Task) {
        let dest = t.destination();
        let label = dest.as_ref().map_or_else(
            || "自动识别".to_string(),
            |target| {
                self.remote
                    .hosts
                    .get(&target.server)
                    .and_then(|host| host.panes.iter().find(|pane| pane.id == target.pane))
                    .map_or_else(
                        || target.label(),
                        |pane| format!("{} / {}", target.server, pane.name()),
                    )
            },
        );
        let busy = t.execution.step().is_some();
        if self
            .remote
            .mismatch
            .get(&t.id)
            .is_some_and(|run| run == t.execution.run())
        {
            ui.colored_label(RUST, "已忽略不匹配的回报。请核对会话和汇报顺序。");
        }
        for alias in &self.config.servers {
            if t.wants_remote(alias)
                && let Some(h) = self.remote.hosts.get(alias)
                && !h.problem.is_empty()
            {
                ui.colored_label(RUST, format!("{alias} · {} 将自动重试。", h.problem));
            }
        }
        let mut change = None;
        let mut settings = false;
        eframe::egui::CollapsingHeader::new(format!("Codex 会话    ·    {label}"))
            .id_salt(("choose", t.id))
            .show(ui, |ui| {
                if busy {
                    ui.label("本轮已绑定会话。验收或解除关联后可切换。");
                    if t.execution.review().is_none() {
                        let pending = self
                            .remote
                            .hosts
                            .iter()
                            .any(|(name, host)| t.wants_remote(name) && host.poll.is_some());
                        if pending {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                crate::integrations::hint(ui, "正在同步进度…");
                            });
                        } else if quiet(ui, "立即同步") {
                            self.remote.refresh();
                            self.last_poll = Instant::now() - Duration::from_secs(6);
                            ui.ctx().request_repaint();
                        }
                    }
                } else {
                    if dest.is_some() {
                        if secondary(ui, "解除会话绑定") {
                            change = Some(None);
                        }
                    } else {
                        crate::integrations::hint(ui, "首个有效回报会绑定会话，也可先指定面板。");
                    }
                    for alias in &self.config.servers {
                        let host = self.remote.hosts.entry(alias.clone()).or_default();
                        if let Some(target) = ui
                            .push_id(alias, |ui| host.choose(ui, alias, dest.as_ref()))
                            .inner
                        {
                            change = Some(Some(target));
                        }
                    }
                    ui.collapsing("本机 Herdr", |ui| {
                        if let Some(pane) = self.herdr.pick_local(ui, dest.as_ref()) {
                            change = Some(Some(Target {
                                pane,
                                ..Default::default()
                            }));
                        }
                    });
                }
                settings = quiet(ui, "管理远程连接");
            });
        if settings {
            self.act(Action::Settings);
            self.tab = 3;
        }
        if let Some(target) = change {
            let mut b = self.board.clone();
            if let Some(work) = b
                .tasks
                .iter_mut()
                .find(|w| w.id == t.id && w.execution.step().is_none())
            {
                work.session = target
                    .as_ref()
                    .filter(|d| d.server.is_empty())
                    .map_or_else(String::new, |d| format!("herdr:{}", d.pane));
                work.target = target;
                self.commit(b);
            }
        }
        ui.add_space(5.);
    }
}
impl Host {
    fn choose(&mut self, ui: &mut Ui, alias: &str, dest: Option<&Target>) -> Option<Target> {
        ui.horizontal_wrapped(|ui| {
            ui.strong(alias);
            if self.command.is_some() {
                ui.spinner();
            } else if quiet(ui, "刷新面板") {
                self.command = Some(spawn(ui.ctx(), alias, Job::List));
            }
        });
        if self.panes.is_empty() && !self.message.is_empty() {
            crate::integrations::hint(ui, &self.message);
        }
        eframe::egui::ScrollArea::vertical()
            .id_salt("panes")
            .max_height(180.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for pane in &self.panes {
                    let status = match pane.status.as_str() {
                        "working" => "工作中",
                        "idle" => "空闲",
                        "waiting" => "等待输入",
                        other => other,
                    };
                    let name = if self
                        .panes
                        .iter()
                        .filter(|p| p.name() == pane.name())
                        .count()
                        > 1
                    {
                        format!("{} ({})", pane.name(), pane.id)
                    } else {
                        pane.name().to_string()
                    };
                    let title = format!(
                        "{}  /  {}    {}    {status}",
                        pane.workspace, name, pane.agent
                    );
                    let selected = dest.is_some_and(|d| d.server == alias && d.pane == pane.id);
                    if crate::theme::choice(ui, selected, title).clicked() && !selected {
                        return Some(Target {
                            server: alias.into(),
                            pane: pane.id.clone(),
                            thread: String::new(),
                        });
                    }
                }
                None
            })
            .inner
    }
}
