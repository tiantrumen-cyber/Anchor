use super::*;
use std::path::{Path, PathBuf};
#[derive(Default)]
pub struct Bridge {
    task: u64,
    msg: String,
    rx: Option<mpsc::Receiver<Result<Task, String>>>,
    feedback: String,
}
const SKILL: &str = include_str!("../plugins/codex/anchor-report/SKILL.md");
const SCRIPT: &str = include_str!("../plugins/codex/anchor-report/scripts/report.py");
const MCP: &str = include_str!("../plugins/dsh/anchor.mjs");
fn skill_path() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME")
        .filter(|x| !x.is_empty())
        .map(PathBuf::from)
        .or_else(|| directories::BaseDirs::new().map(|d| d.home_dir().join(".codex")))
        .map(|d| d.join("skills/anchor-report"))
}
fn install(root: &Path) -> Result<(), String> {
    if root.exists() {
        return Err("该目录已有 Skill，为保护本地修改，没有覆盖。".into());
    }
    let parent = root.parent().ok_or("目录无效")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let tmp = parent.join(format!(
        ".anchor-{}",
        chrono::Local::now().timestamp_micros()
    ));
    fs::create_dir(&tmp)
        .and_then(|_| fs::create_dir(tmp.join("scripts")))
        .and_then(|_| fs::write(tmp.join("scripts/report.py"), SCRIPT))
        .and_then(|_| fs::write(tmp.join("SKILL.md"), SKILL))
        .and_then(|_| fs::rename(tmp, root))
        .map_err(|e| e.to_string())
}
fn upgrade(root: &Path) -> Result<String, String> {
    if !root.is_dir() || root.is_symlink() {
        return Err("请先核对 Skill 目录".into());
    }
    let backup = root
        .parent()
        .and_then(Path::parent)
        .ok_or("无法定位备份目录")?
        .join("anchor-skill-backups")
        .join(chrono::Local::now().timestamp_micros().to_string());
    fs::create_dir_all(backup.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::rename(root, &backup).map_err(|e| e.to_string())?;
    if let Err(e) = install(root) {
        fs::rename(&backup, root)
            .map_err(|_| format!("更新失败，原版保存在 {}", backup.display()))?;
        return Err(e);
    }
    Ok(format!(
        "已更新，请新开会话。旧版备份在 {}",
        backup.display()
    ))
}
fn mcp_config(root: &Path, inbox: &Path) -> Result<String, String> {
    let path = root.join("anchor-mcp-v05.mjs");
    if !path.exists() {
        fs::write(&path, MCP).map_err(|e| e.to_string())?
    }
    if fs::read_to_string(&path).ok().as_deref() != Some(MCP) {
        return Err("本地脚本已变更，请核对文件后重试".into());
    }
    Ok(
        serde_json::json!({"mcpServers":{"anchor":{"command":"node","args":[path,inbox]}}})
            .to_string(),
    )
}
fn parse_task(text: &str) -> Result<Task, String> {
    #[derive(serde::Deserialize)]
    struct Suggestion {
        title: String,
        #[serde(default)]
        project: String,
        #[serde(default)]
        report_at: String,
        #[serde(default)]
        ai: Vec<usize>,
        why: String,
        next: String,
        steps: Vec<String>,
        later: Vec<String>,
    }
    let draft = text
        .find('{')
        .zip(text.rfind('}'))
        .and_then(|(a, b)| text.get(a..=b))
        .and_then(|s| serde_json::from_str::<Suggestion>(s).ok())
        .ok_or("没有生成完整的任务草稿。可重试或手动转为任务。")?;
    if draft.title.trim().is_empty()
        || draft.steps.is_empty()
        || draft.steps.len() > 8
        || draft.steps.iter().any(|s| s.trim().is_empty())
    {
        return Err("请重试，模型没有给出可执行的阶段目标。".into());
    }
    Ok(Task {
        title: draft.title,
        report_at: draft.report_at,
        project: draft.project,
        why: draft.why,
        next: draft.next,
        status: "待安排".into(),
        steps: draft
            .steps
            .into_iter()
            .enumerate()
            .map(|(i, text)| Step {
                delegate: draft.ai.contains(&(i + 1)).then_some(true),
                detail: if draft.ai.contains(&(i + 1)) {
                    "可交给 AI · 先核对输入和验收条件".into()
                } else {
                    String::new()
                },
                text,
                ..Default::default()
            })
            .collect(),
        later: draft.later,
        ..Default::default()
    })
}
pub fn decompose(a: &ChatAdvisor, b: &Board, discussion: &str) -> Result<Task, String> {
    let input = serde_json::json!({"preferences":b.memory,"work":discussion}).to_string();
    parse_task(&a.request(r#"将用户原话整理成一个可验证的工作阶段。尽量先启动低成本、材料齐全的 AI 步骤，其余按重要性排序。优先找到能回答领导问题的最早汇报节点，不编造已完成进度、数值和可用资源。只输出 JSON 对象。title 是简短工作名，why 是动机和已知进展，next 是第一步，steps 是 2 至 4 条具体动作的字符串数组，ai 是已有输入、可独立交给 AI 且产出易检查的步骤序号数组，检查所有步骤，排除需等待上游结果、占用设备或人工批准的动作。该数组从 1 开始，可为空。report_at 是做到哪里、能汇报什么的一句话，later 是推迟步骤字符串数组。"#,&input,false)?)
}
pub(crate) fn heading(ui: &mut Ui, text: impl Into<String>) {
    ui.label(
        RichText::new(text)
            .font(FontId::new(18., FontFamily::Name("Bold".into())))
            .color(crate::theme::INK),
    );
}
pub(crate) fn hint(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).size(14.).color(crate::theme::MUTED));
}
pub(crate) fn rule(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 14.), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, (1., crate::theme::LINE));
}
impl Anchor {
    pub fn codex_setup(&mut self, ui: &mut Ui) {
        use crate::dialogs::{primary, secondary};
        let dir = self.config.source(self.store.root()).0;
        let s = &mut self.bridge;
        heading(ui, "本机 Codex");
        hint(
            ui,
            "安装 Skill 或配置 MCP，任选一种。新开 Codex 会话后，粘贴工作页的步骤指令。",
        );
        ui.horizontal_wrapped(|ui|{
            if let Some(root)=if cfg!(test){Some(self.store.root().join("skills/anchor-report"))}else{skill_path()}{
                let exists=root.join("SKILL.md").exists();
                let changed=exists && (fs::read_to_string(root.join("scripts/report.py")).ok().as_deref()!=Some(SCRIPT)||fs::read_to_string(root.join("SKILL.md")).ok().as_deref()!=Some(SKILL));
                if changed {
                    if primary(ui,"备份并更新 Codex Skill"){
                        s.msg=upgrade(&root).unwrap_or_else(|e|format!("更新失败 · {e}"));
                    }
                }else if exists{
                    ui.label(RichText::new("Skill 已安装").size(15.).color(crate::theme::TEAL));
                }else if primary(ui,"安装 Codex Skill"){
                    s.msg=install(&root).map(|_|"安装成功。打开新 Codex 会话并粘贴步骤指令。".to_string()).unwrap_or_else(|e|format!("安装失败 · {e}"));
                }
            }else{hint(ui,"找不到 Codex 目录，请先配置 CODEX_HOME。");}
            if secondary(ui,"复制 MCP 配置"){
                s.msg=match mcp_config(self.store.root(),&dir){Ok(txt)=>{ui.ctx().copy_text(txt);"已复制本机 stdio 配置。在 DSH 中填写 command 和 args，需 Node 22+。".into()},Err(e)=>format!("配置生成失败 · {e}")};
            }
            if secondary(ui,"测试汇报"){
                let id=format!("probe-{}",chrono::Local::now().timestamp_micros());
                let data=serde_json::json!({"task_id":0,"id":id,"summary":"测试汇报 · 可直接忽略","status":"测试","next":"检查收件是否正常"});
                s.msg=match fs::create_dir_all(&dir).and_then(|_|fs::write(dir.join(format!("{id}.json")),data.to_string())){Ok(_)=>{self.last_poll=Instant::now()-Duration::from_secs(30);ui.ctx().request_repaint();"已发送。到「待确认」查看，测试不会更新工作。".into()},Err(e)=>format!("测试失败 · {e}")};
            }
        });
        if !s.msg.is_empty() {
            let tone = if s.msg.contains("失败") {
                crate::theme::RUST
            } else {
                crate::theme::TEAL
            };
            ui.label(RichText::new(&s.msg).size(14.).color(tone));
        }
        rule(ui);
        heading(ui, "普通汇报");
        let rows: Vec<_> = self.board.tasks.iter().filter(|t| !t.done).collect();
        if !rows.iter().any(|t| t.id == s.task) {
            s.task = rows
                .iter()
                .find(|t| t.id == self.board.current)
                .or(rows.first())
                .map_or(0, |t| t.id);
        }
        if let Some(t) = rows.iter().find(|t| t.id == s.task) {
            hint(
                ui,
                "只需汇报进展时，选择一项工作，把绑定指令粘贴到对应会话。",
            );
            CollapsingHeader::new(
                RichText::new(format!("工作 · {}", t.title))
                    .size(16.)
                    .color(crate::theme::INK),
            )
            .id_salt("binding_work")
            .show(ui, |ui| {
                for x in &rows {
                    if crate::theme::choice(ui, s.task == x.id, &x.title).clicked() {
                        s.task = x.id;
                    }
                }
            });
            if secondary(ui, "复制绑定指令") {
                ui.ctx().copy_text(format!("使用 $anchor-report，绑定 Anchor 任务 {}。在有可核实进展、阻塞或待验收时用 --inbox \"{}\" 提交简要阶段汇报。仅在本机或已挂载该目录时写入，远程机器请先确认映射路径。不要代替我验收。",s.task,dir.display()));
                s.msg = "已复制绑定指令，粘贴到对应的 Codex 会话即可。".into();
            }
        } else {
            hint(ui, "添加第一项工作后，就可以复制绑定指令。");
        }
        rule(ui);
        heading(ui, "远程 Codex");
        hint(
            ui,
            "Codex 运行在服务器上时，通过 SSH 连接 Herdr 并部署汇报 Skill。",
        );
        if secondary(ui, "连接远程 Herdr") {
            self.act(Action::Settings);
            self.tab = 3;
        }
    }
    pub fn timeline_ui(&mut self, ui: &mut Ui) {
        let id = self.draft.id;
        ui.label(self.config.timeline.describe(id));
        ui.horizontal_wrapped(|ui| {
            for (j, title) in ["领导刚问过", "已向领导汇报", "确认有进展"]
                .iter()
                .enumerate()
            {
                if crate::dialogs::secondary(ui, title) {
                    let mut c = self.config.clone();
                    match j {
                        0 => c.timeline.asked(id),
                        1 => c.timeline.reported(id),
                        _ => c.timeline.advanced(id),
                    }
                    if self.save_config(c) {
                        self.notice = format!("已记录「{title}」，今日建议已更新");
                    }
                }
            }
        });
    }
    pub fn plan_ui(&mut self, ui: &mut Ui) {
        ui.label(self.config.timeline.plan(&self.board));
        if let Some(id) = self.config.timeline.recommendation(&self.board) {
            if self.board.current != id && ui.button("采用建议，切换今日重点").clicked()
            {
                let mut b = self.board.clone();
                b.current = id;
                self.commit(b);
            }
        }
    }
    pub fn breakdown_ui(&mut self, ui: &mut Ui, ctx: &Context) {
        if self.config.endpoint.is_empty() {
            if crate::dialogs::secondary(ui, "配置模型，启用讨论和阶段拆解") {
                self.act(Action::Settings);
                self.tab = 1;
            }
            return;
        }
        if let Some(rx) = &self.bridge.rx {
            if let Ok(res) = rx.try_recv() {
                self.bridge.rx = None;
                match res {
                    Ok(t) => {
                        self.act(Action::New);
                        self.draft = t;
                        self.notice = "草稿已生成，请核对后再保存。".into()
                    }
                    Err(e) => self.bridge.feedback = e,
                }
            } else {
                ui.spinner();
                ui.label("正在拆解第一阶段…");
            }
            return;
        }
        if ui
            .add_enabled(
                self.pending.is_none() && !self.question.trim().is_empty(),
                Button::new("根据讨论生成阶段草稿"),
            )
            .clicked()
        {
            let a = ChatAdvisor::new(&self.config, "");
            let b = self.board.clone();
            let discussion = format!("{}\n{}", self.history, self.question);
            let (tx, rx) = mpsc::channel();
            self.bridge.rx = Some(rx);
            self.bridge.feedback.clear();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(decompose(&a, &b, &discussion));
                ctx.request_repaint()
            });
        }
        if !self.bridge.feedback.is_empty() {
            ui.label(&self.bridge.feedback);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draft_needs_review() {
        let t=parse_task(r#"{"title":"验证数据","project":"新项目","why":"验证","next":"汇总","steps":["对照"],"later":[]}"#).unwrap();
        assert!(!t.done && !t.today && t.id == 0 && !t.steps[0].done);
        assert!(parse_task("{}").is_err());
    }
    #[test]
    fn install_only_once() {
        let tmp =
            PathBuf::from("target").join(format!("qa-{}", chrono::Local::now().timestamp_micros()));
        let path = tmp.join("skills/anchor-report");
        install(&path).unwrap();
        assert!(install(&path).is_err());
        assert!(path.join("scripts/report.py").is_file());
        fs::write(path.join("SKILL.md"), "custom").unwrap();
        upgrade(&path).unwrap();
        assert_eq!(fs::read_to_string(path.join("SKILL.md")).unwrap(), SKILL);
        assert!(tmp.join("anchor-skill-backups").exists());
        assert!(
            mcp_config(&tmp, &tmp.join("updates"))
                .unwrap()
                .contains("mcpServers")
        );
    }
}
