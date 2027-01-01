//! One active step per task. Reports are evidence, never completion authority.
use crate::services::Update;
use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Identity {
    pub pane: String,
    pub thread: String,
    pub host: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Execution {
    source: String,
    owner: Option<Identity>,
    run_id: String,
    task_id: u64,
    step: usize,
    seq: u32,
    phase: String,
    received: i64,
    detail: String,
    // Exact clipboard text for retrying the same handoff until the first valid report.
    #[serde(skip_serializing_if = "String::is_empty")]
    pending_prompt: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    manual_delivery: String,
}

/// Reserve this namespace even for stale or malformed reports. Do not hand
/// them to the legacy review path after the step was replaced or deleted.
pub fn tracked(u: &Update) -> bool {
    u.id.starts_with("ax1-")
}

impl Execution {
    pub fn start(&mut self, step: usize, task_id: u64, title: &str, instruction: &str) -> String {
        let mut bytes = [0u8; 16];
        if getrandom::fill(&mut bytes).is_err() {
            return "无法生成本次执行标识，请重试。".into();
        }
        let run_id = format!("ax1-{:032x}", u128::from_be_bytes(bytes));
        *self = Self {
            run_id: run_id.clone(),
            task_id,
            step,
            ..Self::default()
        };
        format!(
            "工作 #{task_id}「{title}」· 步骤 {}\n{instruction}\n\n\
本次只处理这个步骤。先核实材料和权限，不改动原始数据、不启动其他会话。\
使用 $anchor-report 或 MCP propose_progress 回报，任选一种。\
绑定 task_id={task_id}，run_id={run_id}。仅在实际接手时发送 started，随后依次回报有实质变化的 progress、需要我处理的 blocked、最终交付的 finished。\
seq 从 1 起，每次成功写入后加 1。每次附 summary 和 next，最终写清产物位置、证据、限制和待核对项，交付即停，由我验收。\
没有回报工具或写入失败时请直接说明并向用户提供交付摘要和证据，由用户在 Anchor 手工录入待验收；禁止补造历史回报或声称已发送。不要发送密钥或原始日志。\n\
Skill 参数示例：--task {task_id} --run-id {run_id} --seq 1 --phase started --summary \"已接手本步骤\" --next \"核对输入材料\"\n\
MCP 同名字段使用 task_id、run_id、seq、phase、summary、next。",
            step + 1
        )
    }

    pub fn sequence(&self) -> u32 {
        self.seq
    }
    pub fn run(&self) -> &str {
        &self.run_id
    }

    pub fn owner(&self) -> Option<&Identity> {
        self.owner.as_ref()
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn waiting(&self) -> bool {
        self.seq == 0 && !self.run_id.is_empty()
    }
    pub fn record_manual(&mut self, text: &str) -> Result<(), &'static str> {
        let text = text.trim();
        if self.step().is_none() || self.review().is_some() {
            return Err("当前执行已变化或已有待验收结果。");
        }
        if text.is_empty() || text.chars().count() > 8000 {
            return Err("请填写不超过 8000 字的交付摘要和证据。");
        }
        self.manual_delivery = text.to_owned();
        Ok(())
    }
    pub fn is_manual(&self) -> bool {
        !self.manual_delivery.is_empty()
    }
    pub fn clear_manual(&mut self) {
        self.manual_delivery.clear();
    }
    pub fn remember_prompt(&mut self, prompt: &str) {
        if self.waiting() {
            self.pending_prompt = prompt.to_owned();
        }
    }

    pub fn pending_prompt(&self) -> Option<&str> {
        (self.waiting() && !self.pending_prompt.is_empty()).then_some(&self.pending_prompt)
    }
    #[cfg(test)]
    pub fn receive(&mut self, u: &Update) -> bool {
        self.receive_from(u, "", None)
    }

    /// The caller supplies the transport alias. Never infer it from report data.
    pub fn receive_from(
        &mut self,
        u: &Update,
        source: &str,
        expected: Option<(&str, &str)>,
    ) -> bool {
        if self.run_id.is_empty()
            || self.task_id != u.task_id
            || self.phase == "finished"
            || u.summary.trim().is_empty()
            || u.next.trim().is_empty()
        {
            return false;
        }
        let mut parts = u.id.split('.');
        let (Some(run), Some(number), Some(phase), Some(nonce), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            return false;
        };
        if run != self.run_id
            || number.len() != 10
            || !number.bytes().all(|c| c.is_ascii_digit())
            || nonce.len() != 32
            || !nonce.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return false;
        }
        let Ok(seq) = number.parse::<u32>() else {
            return false;
        };
        if self.seq.checked_add(1) != Some(seq)
            || !(matches!((self.seq, phase), (0, "started"))
                || (self.seq > 0 && matches!(phase, "progress" | "blocked" | "finished")))
        {
            return false;
        }
        let identity = u.identity.as_ref();
        if identity.is_some_and(|i| {
            [&i.host, &i.pane, &i.thread]
                .iter()
                .any(|s| s.len() > 256 || s.chars().any(char::is_control))
        }) {
            return false;
        }
        if let Some((alias, pane)) = expected {
            if source != alias || pane.trim().is_empty() || identity.is_none_or(|i| i.pane != pane)
            {
                return false;
            }
        }
        if (!source.is_empty() || expected.is_some())
            && identity.is_none_or(|i| {
                i.pane.trim().is_empty() || i.thread.trim().is_empty() || i.host.trim().is_empty()
            })
        {
            return false;
        }
        if self.seq == 0 {
            self.pending_prompt.clear();
            self.source = source.to_owned();
            self.owner = identity.cloned();
        } else if self.source != source || self.owner.as_ref() != identity {
            return false;
        }
        self.seq = seq;
        self.phase = phase.into();
        self.received = Local::now().timestamp();
        self.detail = format!("{}\n下一步：{}", u.summary.trim(), u.next.trim());
        true
    }

    pub fn status(&self) -> &str {
        if self.is_manual() {
            return "待我确认";
        }
        match self.phase.as_str() {
            "finished" => "待我确认",
            "blocked" => "已阻塞",
            "started" | "progress"
                if Local::now().timestamp().saturating_sub(self.received) >= 86400 =>
            {
                "状态未知"
            }
            "started" | "progress" => "执行中",
            _ if !self.run_id.is_empty() => "已复制，待接入",
            _ => "",
        }
    }

    pub fn step(&self) -> Option<usize> {
        (!self.run_id.is_empty()).then_some(self.step)
    }

    pub fn review(&self) -> Option<String> {
        if self.is_manual() {
            Some(format!(
                "用户手工转录的交付与证据（未经自动验证）：\n{}",
                self.manual_delivery
            ))
        } else {
            (self.phase == "finished").then(|| self.detail.clone())
        }
    }
    pub fn real_finished(&self) -> bool {
        self.phase == "finished"
    }

    pub fn summary(&self) -> String {
        if self.run_id.is_empty() {
            return String::new();
        }
        if self.is_manual() {
            let manual = self.review().unwrap_or_default();
            return if self.seq > 0 {
                format!(
                    "{manual}\n\n另收到真实会话回报（保留供核对）：\n{}",
                    self.detail
                )
            } else {
                manual
            };
        }
        if self.seq == 0 {
            return "尚未收到开始回报，请自行将指令发给目标会话。".into();
        }
        let stamp = Local
            .timestamp_opt(self.received, 0)
            .single()
            .map(|v| v.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_default();
        format!("最近回报 {stamp} · {}\n{}", self.status(), self.detail)
    }

    pub fn finish(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn report(run: &str, n: u32, phase: &str) -> Update {
        Update {
            id: format!("{run}.{n:010}.{phase}.{:032x}", n),
            identity: None,
            task_id: 7,
            summary: "已整理表格".into(),
            next: "核对来源".into(),
            status: "已完成".into(),
        }
    }

    #[test]
    fn handshake_order_resume_and_manual_review() {
        let mut x = Execution::default();
        let prompt = x.start(2, 7, "测试", "核对材料");
        let run = x.run_id.clone();
        assert!(prompt.contains(&run));
        assert_eq!(x.step(), Some(2));
        assert_eq!(x.status(), "已复制，待接入");
        assert!(!x.receive(&report(&run, 1, "finished")));
        let mut wrong = report(&run, 1, "started");
        wrong.task_id = 9;
        assert!(!x.receive(&wrong));
        assert!(x.receive(&report(&run, 1, "started")));
        assert!(!x.receive(&report(&run, 1, "started")));
        assert!(!x.receive(&report(&run, 3, "finished")));
        assert_eq!(x.status(), "执行中");
        x.received -= 86401;
        assert_eq!(x.status(), "状态未知");
        assert!(x.receive(&report(&run, 2, "blocked")));
        assert_eq!(x.status(), "已阻塞");
        assert_eq!(x.review(), None);
        let mut x: Execution = serde_json::from_str(&serde_json::to_string(&x).unwrap()).unwrap();
        assert!(x.receive(&report(&run, 3, "progress")));
        assert!(x.receive(&report(&run, 4, "finished")));
        assert!(!x.receive(&report(&run, 5, "progress")));
        assert_eq!(x.status(), "待我确认");
        assert!(x.review().unwrap().contains("核对来源"));
        assert!(x.summary().contains("已整理表格"));
        x.finish();
        assert_eq!(x.status(), "");
        assert_eq!(x.step(), None);
        assert!(!x.receive(&report(&run, 1, "started")));
    }

    #[test]
    fn remote_handshake_locks_source_and_owner_across_restart() {
        let mut x = Execution::default();
        x.start(0, 7, "测试", "整理");
        let run = x.run().to_owned();
        let expected = Some(("server-a", "pane-2"));
        let mut first = report(&run, 1, "started");
        assert!(!x.receive_from(&first, "server-a", expected));
        let owner = Identity {
            pane: "pane-2".into(),
            thread: "session-1".into(),
            host: "a".into(),
        };
        first.identity = Some(owner.clone());
        assert!(!x.receive_from(&first, "server-b", expected));
        assert!(!x.receive_from(&first, "", expected));
        assert!(!x.receive_from(&first, "server-a", Some(("server-a", "other"))));
        assert_eq!(x.owner(), None);
        assert!(x.receive_from(&first, "server-a", expected));
        let mut x: Execution = serde_json::from_str(&serde_json::to_string(&x).unwrap()).unwrap();
        assert_eq!(x.source(), "server-a");
        assert_eq!(x.owner(), Some(&owner));
        assert!(!x.receive_from(&first, "server-a", expected));
        let mut next = report(&run, 2, "finished");
        assert!(!x.receive_from(&next, "server-a", None));
        for stale in [
            Identity {
                pane: "changed".into(),
                ..owner.clone()
            },
            Identity {
                thread: "changed".into(),
                ..owner.clone()
            },
            Identity {
                host: "changed".into(),
                ..owner.clone()
            },
            Identity {
                thread: String::new(),
                ..owner.clone()
            },
        ] {
            next.identity = Some(stale);
            assert!(!x.receive_from(&next, "server-a", None));
        }
        next.identity = Some(owner);
        assert!(!x.receive_from(&next, "server-b", None));
        assert!(!x.receive(&next));
        assert!(x.review().is_none());
        assert!(x.receive_from(&next, "server-a", expected));
        x.finish();
        assert!(x.owner().is_none() && x.source().is_empty() && x.run().is_empty());
    }

    #[test]
    fn replacement_cannot_be_revived_by_old_or_legacy_reports() {
        let mut x = Execution::default();
        x.start(0, 7, "测试", "整理");
        let mut stale = report(&x.run_id, 1, "started");
        x.start(0, 7, "测试", "补充");
        assert!(tracked(&stale));
        assert!(!x.receive(&stale));
        stale.id = "20261227T123000-dsh-legacy".into();
        assert!(!tracked(&stale));
        assert!(!x.receive(&stale));
    }
}
