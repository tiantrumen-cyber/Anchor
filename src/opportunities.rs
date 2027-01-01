//! Home suggestions are ephemeral. Only an explicit handoff can change a work item.
use crate::{
    Anchor,
    model::{Board, Step, Task},
    services::Config,
    work,
};
use eframe::egui::Context;
use std::sync::mpsc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub task: u64,
    pub step: Option<usize>,
    pub action: String,
    pub outcome: String,
    pub basis: String,
    pub inferred: bool,
    pub pending_run: Option<String>,
}

fn any(s: &str, terms: &[&str]) -> bool {
    terms.iter().any(|k| s.contains(k))
}
pub fn waiting(t: &Task) -> bool {
    any(
        &t.status,
        &[
            "等待",
            "阻塞",
            "阻挡",
            "受阻",
            "排查中",
            "执行中",
            "待验收",
            "待确认",
            "暂停",
            "搁置",
            "推迟",
            "待回复",
        ],
    )
}
fn unsuitable(text: &str) -> bool {
    any(
        text,
        &[
            "亲自",
            "人工确认",
            "我来",
            "等待",
            "等到",
            "等回复",
            "收到后",
            "确认后",
            "完成后",
            "通过后",
            "之后再",
            "依赖上一步",
            "拿到后",
            "缺少",
            "暂无数据",
            "尚未提供",
            "尚未拿到",
            "无权限",
            "不要交给",
            "不交给",
            "不适合 AI",
            "实机",
            "上板",
            "部署到",
            "发送给",
            "联系同事",
            "审批",
            "发布到",
            "直接上线",
            "签字",
            "开会沟通",
            "重启设备",
            "先别",
            "必须先",
            "再汇总",
            "待提供",
            "提供后",
            "交付后",
            "测试后",
            "评审后",
            "结束后",
            "到位后",
            "安装后",
            "编译后",
            "反馈后",
            "返回后",
            "回复后",
            "同意后",
            "到货后",
            "拿到数据",
            "依赖前",
            "待定",
            "资料不足",
            "数据未齐",
            "暂无权限",
            "缺失输入",
            "缺数据",
            "未准备好",
        ],
    ) || (text.starts_with('等') && !text.starts_with("等效"))
}
pub fn eligible(t: &Task, index: Option<usize>) -> bool {
    if t.done || t.execution.step().is_some() || waiting(t) {
        return false;
    }
    match index {
        Some(i) => t.steps.get(i).is_some_and(|s| {
            !s.done
                && s.delegate != Some(false)
                && !s.text.trim().is_empty()
                && !unsuitable(&s.text)
                && !unsuitable(&s.detail)
        }),
        None => {
            t.steps.is_empty()
                && !t.title.trim().is_empty()
                && !unsuitable(&t.title)
                && !unsuitable(&t.next)
                && !unsuitable(&t.why)
        }
    }
}
fn kind(action: &str) -> Option<(&'static str, &'static str)> {
    if any(
        action,
        &[
            "调研",
            "资料检索",
            "查阅",
            "搜集资料",
            "对比方案",
            "方案对比",
            "研究方案",
            "梳理方案",
        ],
    ) {
        Some((
            "方案对比与建议",
            "列出依据和适用条件，给出验证方法后停止，不占用设备。",
        ))
    } else if any(
        action,
        &[
            "排查",
            "定位问题",
            "分析日志",
            "分析报错",
            "分析原因",
            "根因分析",
            "对照日志",
        ],
    ) {
        Some((
            "可能原因和验证步骤",
            "只读已有日志和代码，区分证据与猜测，不改代码。",
        ))
    } else if any(
        action,
        &[
            "清单",
            "检查表",
            "测试用例",
            "测试计划",
            "测试方案",
            "验证方案",
            "列出",
            "列举",
        ],
    ) {
        Some((
            "可逐项核对的清单",
            "依据现有范围列出条件、检查项和预期结果，不执行测试。",
        ))
    } else if any(
        action,
        &[
            "起草",
            "草拟",
            "拟定",
            "草稿",
            "初稿",
            "撰写",
            "写周报",
            "编写文档",
            "写出阶段结论",
        ],
    ) {
        Some((
            "待审阅的初稿",
            "只依据已确认事实，缺失内容标为待补充，不对外发送。",
        ))
    } else if any(
        action,
        &[
            "汇总",
            "整理",
            "梳理",
            "归纳",
            "提炼",
            "总结",
            "摘要",
            "统计",
            "对比数据",
            "分析数据",
            "标注复测",
        ],
    ) {
        Some((
            "摘要和待核对项",
            "先核对已有材料和来源，写明结论、局限和缺项，不补造数据。",
        ))
    } else {
        None
    }
}
pub fn local(t: &Task, index: Option<usize>) -> Option<Candidate> {
    if !eligible(t, index) {
        return None;
    }
    let step = index.map(|i| &t.steps[i]);
    let marked =
        step.is_some_and(|s| s.delegate == Some(true) || s.detail.starts_with("可交给 AI"));
    let action = step.map(|s| s.text.trim()).unwrap_or_else(|| {
        if t.next.trim().is_empty() {
            t.title.trim()
        } else {
            t.next.trim()
        }
    });
    if action.is_empty() || (!marked && action.chars().count() > 96) {
        return None;
    }
    let (outcome, basis) = match kind(action) {
        Some(pair) => pair,
        None if marked => (
            "阶段结果和核对依据",
            "核实所需输入，完成这一项后停止，说明结果、依据和限制。",
        ),
        None => return None,
    };
    Some(Candidate {
        task: t.id,
        step: index,
        action: action.into(),
        outcome: outcome.into(),
        basis: basis.into(),
        inferred: !marked,
        pending_run: None,
    })
}

type ResultRows = Result<Vec<Candidate>, String>;
#[derive(Default)]
pub(crate) struct Discovery {
    pending: Option<mpsc::Receiver<ResultRows>>,
    snapshot: Vec<Task>,
    rows: Vec<Candidate>,
    pub message: String,
}

impl Discovery {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn start(&mut self, ctx: &Context, b: &Board, c: &Config) {
        if self.busy() || c.endpoint.trim().is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.snapshot = b
            .tasks
            .iter()
            .filter(|t| !t.done && t.execution.step().is_none())
            .cloned()
            .collect();
        self.rows.clear();
        self.message.clear();
        let snapshot = Board {
            tasks: self.snapshot.clone(),
            ..Default::default()
        };
        let c = c.clone();
        let ctx = ctx.clone();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(crate::opportunity_scan::scan(&snapshot, &c));
            ctx.request_repaint();
        });
    }
    pub fn update(&mut self, b: &Board) {
        self.snapshot.retain(|old| b.tasks.iter().any(|t| t == old));
        let prior_count = self.rows.len();
        self.rows
            .retain(|r| self.snapshot.iter().any(|t| t.id == r.task));
        if self.rows.len() != prior_count {
            self.message.clear();
        }
        let Some(rx) = &self.pending else { return };
        let result = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("分析中断，请重试。".into()),
            Ok(r) => r,
        };
        self.pending = None;
        match result {
            Ok(mut rows) => {
                let before = rows.len();
                rows.retain(|r| {
                    self.snapshot
                        .iter()
                        .any(|t| t.id == r.task && eligible(t, r.step))
                        && !unsuitable(&r.action)
                });
                self.message = if before == 0 {
                    "模型未找到额外建议".into()
                } else if rows.is_empty() {
                    "工作已变化或不满足条件，请重新分析".into()
                } else {
                    format!("模型建议 {} 项", rows.len())
                };
                self.rows = rows;
            }
            Err(e) => self.message = format!("分析失败，保留本机建议。{e}"),
        }
    }
    pub fn list(&self, b: &Board) -> Vec<Candidate> {
        b.tasks
            .iter()
            .filter_map(|t| {
                if t.done {
                    return None;
                }
                // A copied instruction reserves this step but does not mean anyone took it.
                // Rebuild the row from the persisted run, even for model-only suggestions.
                if let Some(i) = t.execution.step() {
                    if !t.execution.waiting() || t.execution.is_manual() {
                        return None;
                    }
                    let step = t.steps.get(i)?;
                    return Some(Candidate {
                        task: t.id,
                        step: Some(i),
                        action: step.text.clone(),
                        outcome: "已复制，待接入".into(),
                        basis: "把指令粘贴给目标 Codex 会话。收到接手回报后，可在工作列表跟进。"
                            .into(),
                        inferred: false,
                        pending_run: Some(t.execution.run().to_owned()),
                    });
                }
                let model = self
                    .rows
                    .iter()
                    .find(|r| r.task == t.id && self.snapshot.contains(t));
                let hints = (0..t.steps.len()).filter_map(|i| local(t, Some(i)));
                let explicit = hints.clone().find(|r| !r.inferred);
                if let Some(c) = explicit {
                    return Some(model.filter(|m| m.step == c.step).cloned().unwrap_or(c));
                }
                model
                    .cloned()
                    .or_else(|| hints.into_iter().next())
                    .or_else(|| local(t, None))
            })
            .collect()
    }
}

impl Anchor {
    pub(crate) fn handoff(&mut self, ctx: &Context, selected: &Candidate) {
        if !self.opportunities.list(&self.board).contains(selected) {
            self.notice = "工作已变化，请重新选择。".into();
            return;
        }
        if selected.pending_run.is_some() {
            if let Some(prompt) = self
                .board
                .tasks
                .iter()
                .find(|t| t.id == selected.task)
                .and_then(|t| t.execution.pending_prompt())
            {
                ctx.copy_text(prompt.to_owned());
                self.notice = "已重新复制原指令，请粘贴给同一个 Codex 会话。".into();
            }
            return;
        }
        let mut b = self.board.clone();
        let Some(t) = b.tasks.iter_mut().find(|t| t.id == selected.task) else {
            return;
        };
        if !eligible(t, selected.step) {
            return;
        }
        let i = match selected.step {
            Some(i) => i,
            None => {
                t.steps.push(Step {
                    text: selected.action.clone(),
                    detail: "可交给 AI · 先核对输入和验收条件".into(),
                    delegate: Some(true),
                    done: false,
                });
                0
            }
        };
        let supplied = work::instruction(t, i, "", &self.config.source(self.store.root()).0);
        let mut prompt = match supplied {
            Ok(text) => text,
            Err(e) => {
                self.notice = e;
                return;
            }
        };
        prompt.push_str(&format!(
            "\n预期交付：{}。{}\n仅做本步。缺少输入就说明缺什么并回报 blocked，不执行后续步骤。",
            selected.outcome.trim_end_matches('。'),
            selected.basis
        ));
        t.execution.remember_prompt(&prompt);
        if self.commit(b) {
            ctx.copy_text(prompt);
            self.remote.refresh();
            self.notice.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{OutputCommand, RawInput};
    fn task(id: u64) -> Task {
        Task {
            id,
            title: format!("验证工作 {id}"),
            steps: vec![
                Step {
                    text: "亲自确认接口范围".into(),
                    ..Default::default()
                },
                Step {
                    text: "调研公开的验证方法".into(),
                    ..Default::default()
                },
                Step {
                    text: "整理已有数据".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }
    #[test]
    fn discovers_later_unmarked_steps_in_work_order_and_respects_overrides() {
        let d = Discovery::default();
        let mut a = task(8);
        let mut b = task(5);
        b.steps[2].detail = "可交给 AI · 注明数据来源".into();
        let board = Board {
            tasks: vec![b.clone(), a.clone()],
            ..Default::default()
        };
        let rows = d.list(&board);
        assert_eq!(
            rows.iter().map(|r| (r.task, r.step)).collect::<Vec<_>>(),
            vec![(5, Some(2)), (8, Some(1))]
        );
        assert!(!rows[0].inferred && rows[1].inferred);
        assert!(rows[1].outcome.contains("方案"));
        a.steps[1].delegate = Some(false);
        b.steps[2].delegate = Some(false);
        assert_eq!(
            d.list(&Board {
                tasks: vec![a, b],
                ..Default::default()
            })
            .iter()
            .map(|r| (r.task, r.step))
            .collect::<Vec<_>>(),
            vec![(8, Some(2)), (5, Some(1))]
        );
    }
    fn start_report(task: &Task) -> crate::services::Update {
        crate::services::Update {
            id: format!("{}.0000000001.started.{:032x}", task.execution.run(), 1),
            task_id: task.id,
            identity: Some(crate::execution::Identity {
                pane: "p1".into(),
                thread: "thread-1".into(),
                host: "lab".into(),
            }),
            summary: "已接手".into(),
            next: "检查输入".into(),
            status: "执行中".into(),
        }
    }
    #[test]
    fn pending_row_survives_restart_and_only_a_matching_handshake_removes_it() {
        let mut t = task(7);
        t.target = Some(crate::link::Target {
            server: "lab".into(),
            pane: "p1".into(),
            thread: "thread-1".into(),
        });
        // This step is not a local recommendation. The copy alone determines the row.
        t.execution.start(0, 7, "其他", "执行");
        let started = start_report(&t);
        let mut b: Board = serde_json::from_slice(
            &serde_json::to_vec(&Board {
                tasks: vec![t, task(8)],
                ..Default::default()
            })
            .unwrap(),
        )
        .unwrap();
        let d = Discovery::default();
        let rows = d.list(&b);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].step, Some(0));
        assert_eq!(
            rows[0].pending_run.as_deref(),
            Some(b.tasks[0].execution.run())
        );
        assert!(!eligible(&b.tasks[0], Some(1)));
        assert!(b.tasks[0].execution.pending_prompt().is_none());
        let mut manual = b.clone();
        manual.tasks[0]
            .execution
            .record_manual("手工交付，等待核验")
            .unwrap();
        assert_eq!(d.list(&manual), rows[1..]);
        manual.tasks[0].execution.clear_manual();
        assert_eq!(d.list(&manual), rows);
        let mut wrong = started.clone();
        wrong.identity.as_mut().unwrap().thread = "another".into();
        assert!(!b.tasks[0].take_report("lab", &wrong));
        assert!(!b.tasks[0].take_report("other", &started));
        let mut late = started.clone();
        late.id = late.id.replace(".started.", ".finished.");
        assert!(!b.tasks[0].take_report("lab", &late));
        assert_eq!(d.list(&b), rows);
        assert!(b.tasks[0].take_report("lab", &started));
        assert_eq!(d.list(&b), rows[1..]);
        assert!(!b.tasks[0].steps[0].done);
        assert!(b.events.is_empty());
    }
    #[test]
    fn blocks_done_busy_unavailable_and_rejected_work() {
        let mut b = Board {
            tasks: (1..=6).map(task).collect(),
            ..Default::default()
        };
        b.tasks[0].done = true;
        b.tasks[1].status = "等待回复".into();
        b.tasks[2].execution.start(0, 3, "其他", "执行");
        let started = start_report(&b.tasks[2]);
        assert!(b.tasks[2].take_report("lab", &started));
        b.tasks[3].steps.iter_mut().for_each(|s| s.done = true);
        b.tasks[4]
            .steps
            .iter_mut()
            .for_each(|s| s.delegate = Some(false));
        b.tasks[5].steps = vec![Step {
            text: "审批后再整理数据".into(),
            delegate: Some(true),
            ..Default::default()
        }];
        assert!(Discovery::default().list(&b).is_empty());
    }
    #[test]
    fn scan_cannot_overwrite_edits_or_revive_a_deleted_work() {
        let mut b = Board {
            tasks: vec![task(1), task(2)],
            ..Default::default()
        };
        let (tx, rx) = mpsc::channel();
        let mut d = Discovery {
            snapshot: b.tasks.clone(),
            pending: Some(rx),
            ..Default::default()
        };
        let rows = d.list(&b);
        b.tasks.remove(0);
        b.tasks[0].steps[1].text = "我来操作".into();
        tx.send(Ok(rows.clone())).unwrap();
        d.update(&b);
        assert!(d.rows.is_empty());
        assert!(!d.list(&b).iter().any(|c| rows.contains(c)));
    }
    #[test]
    #[ignore = "requires a new isolated ANCHOR_DATA_DIR"]
    fn clipboard_uses_bound_index_and_new_steps_need_explicit_copy() {
        let path = std::path::PathBuf::from(std::env::var_os("ANCHOR_DATA_DIR").unwrap());
        assert_eq!(
            path.parent().unwrap().canonicalize().unwrap(),
            std::path::Path::new("target").canonicalize().unwrap()
        );
        assert!(!path.exists());
        let mut a = Anchor::new();
        let b = Board {
            tasks: vec![
                task(1),
                Task {
                    id: 2,
                    title: "整理会议记录".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let rows = a.opportunities.list(&b);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].step, None);
        assert!(b.tasks[1].steps.is_empty());
        assert!(a.commit(b.clone()));
        a.selected = Some(2);
        let ctx = Context::default();
        let copy = |a: &mut Anchor, c: &Candidate| {
            let output = ctx.run(RawInput::default(), |ctx| a.handoff(ctx, c));
            output.platform_output.commands.into_iter().find_map(|v| {
                if let OutputCommand::CopyText(s) = v {
                    Some(s)
                } else {
                    None
                }
            })
        };
        let text = copy(&mut a, &rows[0]).unwrap();
        assert!(
            text.contains("步骤 2")
                && text.contains("调研公开的验证方法")
                && text.contains("方案对比与建议")
        );
        assert_eq!(a.board.tasks[0].steps, b.tasks[0].steps);
        assert_eq!(a.board.tasks[0].execution.step(), Some(1));
        assert_eq!(a.selected, Some(2));
        assert!(copy(&mut a, &rows[0]).is_none());
        assert!(copy(&mut a, &rows[1]).unwrap().contains("整理会议记录"));
        let mut restored = Anchor::new();
        assert_eq!(restored.board.tasks[1].steps.len(), 1);
        assert_eq!(restored.board.tasks[1].execution.status(), "已复制，待接入");
        let pending = restored.opportunities.list(&restored.board);
        assert_eq!(pending.len(), 2);
        assert_eq!(pending[1].step, Some(0));
        let before = restored.board.clone();
        assert_eq!(copy(&mut restored, &pending[0]).unwrap(), text);
        assert_eq!(restored.board, before);
        let started = start_report(&restored.board.tasks[0]);
        assert!(restored.board.tasks[0].take_report("lab", &started));
        assert!(restored.board.tasks[0].execution.pending_prompt().is_none());
        assert_eq!(restored.opportunities.list(&restored.board), pending[1..]);
        assert!(copy(&mut restored, &pending[0]).is_none());
        assert!(restored.board.events.is_empty());
    }
}
