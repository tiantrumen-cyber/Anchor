//! SSH jobs stay off the frame thread. Only explicitly added aliases are polled.
use crate::{
    Action, Anchor,
    dialogs::{labeled_field, primary, quiet, secondary},
    link::Target,
    model::Task,
    remote::{self, Pane},
    services::Update,
};
use eframe::egui::{Color32, Context, Ui};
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
    pub fn refresh(&mut self) {
        for host in self.hosts.values_mut() {
            host.checked = None;
        }
    }
}
const WARN: Color32 = Color32::from_rgb(164, 69, 44);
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
        ui.strong("连接服务器上的 Herdr");
        ui.label("使用本机已能免交互登录的 SSH 别名。远端需要 Python 3 和 Herdr。");
        let response = labeled_field(ui, "SSH 主机别名", &mut self.remote.alias, "例如 gpu-lab");
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(eframe::egui::Key::Enter));
        if primary(ui, "添加并检查连接") || enter {
            let alias = self.remote.alias.trim().to_string();
            let mut servers = self.config.servers.clone();
            if !remote::valid_alias(&alias) {
                self.remote.note = "请只填主机别名，不要输入 ssh 命令、密码或端口。".into();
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
            ui.colored_label(WARN, &self.remote.note);
        }
        ui.add_space(6.);
        for alias in self.config.servers.clone() {
            ui.separator();
            let host = self.remote.hosts.entry(alias.clone()).or_default();
            let mut remove = false;
            ui.push_id(&alias, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&alias);
                    if host.command.is_some() {
                        ui.spinner();
                        ui.weak("连接中…");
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
                if !host.message.is_empty() {
                    ui.label(&host.message);
                }
                if !host.problem.is_empty() {
                    ui.colored_label(WARN, &host.problem);
                }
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
        ui.add_space(10.);
        ui.separator();
        ui.strong("首次连接");
        ui.label("1   在每台服务器上部署一次 Skill，然后新开 Codex 会话。");
        ui.label("2   打开工作页，展开「Codex 会话」选择面板，再把步骤指令粘贴给它。");
        ui.label("3   收到回报后，进度会自动更新。最终结果由你验收。");
        ui.add_space(8.);
        ui.weak(
            "检查连接只读取面板信息。部署时会备份已有 Skill，移除连接会停止同步并保留远端文件。",
        );
    }
    pub fn work_connection(&mut self, ui: &mut Ui, t: &Task) {
        let dest = t.destination();
        let label = dest
            .as_ref()
            .map_or_else(|| "自动识别".to_string(), Target::label);
        let busy = t.execution.step().is_some();
        if self
            .remote
            .mismatch
            .get(&t.id)
            .is_some_and(|run| run == t.execution.run())
        {
            ui.colored_label(WARN, "已忽略不匹配的回报。请核对会话和汇报顺序。");
        }
        for alias in &self.config.servers {
            if t.wants_remote(alias)
                && let Some(h) = self.remote.hosts.get(alias)
                && !h.problem.is_empty()
            {
                ui.colored_label(WARN, format!("{alias} · {} 将自动重试。", h.problem));
            }
        }
        let mut change = None;
        let mut settings = false;
        eframe::egui::CollapsingHeader::new(format!("Codex 会话    ·    {label}"))
            .id_salt(("choose",t.id))
            .show(ui,|ui| {
                if busy {
                    ui.label("本轮只接收同一会话的回报。换绑前请先验收或解除本轮关联。");
                    if t.execution.review().is_none() {
                        let pending = self.remote.hosts.iter().any(|(name,host)|t.wants_remote(name) && host.poll.is_some());
                        if pending {
                            ui.horizontal(|ui| {ui.spinner();ui.weak("正在同步进度…");});
                        } else if quiet(ui,"立即同步") {
                            self.remote.refresh();
                            self.last_poll=Instant::now()-Duration::from_secs(6);
                            ui.ctx().request_repaint();
                        }
                    }
                } else {
                    if dest.is_some() {
                        if secondary(ui,"解除会话绑定") { change=Some(None); }
                    } else {
                        ui.weak("把步骤指令粘贴给一个 Codex。首个有效回报会绑定该会话，也可先指定面板。");
                    }
                    for alias in &self.config.servers {
                        let host=self.remote.hosts.entry(alias.clone()).or_default();
                        if let Some(target)=ui.push_id(alias,|ui| host.choose(ui,alias,dest.as_ref())).inner {
                            change=Some(Some(target));
                        }
                    }
                    ui.collapsing("本机 Herdr",|ui| {
                        if let Some(pane)=self.herdr.pick_local(ui,dest.as_ref()) {
                            change=Some(Some(Target{pane,..Default::default()}));
                        }
                    });
                }
                settings=quiet(ui,"管理远程连接");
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
            ui.weak(&self.message);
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
                    let title = format!(
                        "{}  /  {}    {}    {status}",
                        pane.workspace, pane.id, pane.agent
                    );
                    let selected = dest.is_some_and(|d| d.server == alias && d.pane == pane.id);
                    if ui.selectable_label(selected, title).clicked() && !selected {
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
