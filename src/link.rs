//! Work-level routing survives acceptance. A run is unique to one attempt.
use crate::{model::Task, services::Update};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub server: String,
    pub pane: String,
    #[serde(default)]
    pub thread: String,
}

impl Target {
    pub fn label(&self) -> String {
        let mut label = if self.server.is_empty() {
            "本机".into()
        } else {
            self.server.clone()
        };
        if !self.pane.is_empty() {
            label.push_str(&format!("  /  {}", self.pane));
        }
        if !self.thread.is_empty() {
            let suffix: String = self
                .thread
                .chars()
                .rev()
                .take(8)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            label.push_str(&format!("  ·  会话 {suffix}"));
        }
        label
    }
}
impl Task {
    pub fn destination(&self) -> Option<Target> {
        self.target.clone().or_else(|| {
            self.session.strip_prefix("herdr:").map(|pane| Target {
                pane: pane.into(),
                ..Default::default()
            })
        })
    }

    pub fn wants_remote(&self, server: &str) -> bool {
        if self.done || self.execution.run().is_empty() || self.execution.real_finished() {
            return false;
        }
        if !self.execution.waiting() {
            return self.execution.source() == server;
        }
        self.destination().is_none_or(|dest| dest.server == server)
    }

    pub fn take_report(&mut self, server: &str, u: &Update) -> bool {
        let dest = self.destination();
        if let Some(d) = &dest {
            if d.server != server
                || (!d.thread.is_empty()
                    && u.identity.as_ref().is_none_or(|i| i.thread != d.thread))
            {
                return false;
            }
        }
        let expected = dest
            .as_ref()
            .filter(|d| !d.pane.is_empty())
            .map(|d| (d.server.as_str(), d.pane.as_str()));
        if !self.execution.receive_from(u, server, expected) {
            return false;
        }
        if let Some(i) = self
            .execution
            .owner()
            .filter(|i| !i.thread.is_empty() && !i.pane.is_empty())
        {
            self.target = Some(Target {
                server: server.into(),
                pane: i.pane.clone(),
                thread: i.thread.clone(),
            });
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::Identity;
    #[test]
    fn server_pane_session_retry_and_relaunch() {
        let mut t = Task {
            id: 15,
            target: Some(Target {
                server: "gpu".into(),
                pane: "w2:p3".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        t.execution.start(0, 15, "响应时间", "整理已有结果");
        t.execution.record_manual("用户提供的待验收证据").unwrap();
        let mut t: Task = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
        let report = |t: &Task, n, phase: &str, pane: &str, thread: &str| Update {
            id: format!("{}.{n:010}.{phase}.{:032x}", t.execution.run(), n),
            task_id: t.id,
            summary: "首轮已测".into(),
            next: "待复核".into(),
            status: "待确认".into(),
            identity: Some(Identity {
                host: "fixture".into(),
                pane: pane.into(),
                thread: thread.into(),
            }),
        };
        let start = report(&t, 1, "started", "w2:p3", "A");
        assert!(t.wants_remote("gpu") && !t.wants_remote("lab"));
        assert!(!t.take_report("lab", &start));
        assert!(!t.take_report("", &start));
        assert!(!t.take_report("gpu", &report(&t, 1, "started", "w2:p4", "A")));
        assert!(t.take_report("gpu", &start));
        assert!(t.execution.summary().contains("用户提供的待验收证据"));
        assert!(t.wants_remote("gpu"));
        let mut t: Task = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
        assert!(!t.take_report("gpu", &report(&t, 2, "finished", "w2:p3", "B")));
        let finish = report(&t, 2, "finished", "w2:p3", "A");
        assert!(t.take_report("gpu", &finish));
        assert!(t.execution.summary().contains("用户提供的待验收证据"));
        t.execution.clear_manual();
        assert!(t.execution.review().unwrap().contains("首轮已测"));
        assert!(!t.wants_remote("gpu") && !t.done);
        t.execution.start(0, 15, "响应时间", "补充");
        assert!(!t.take_report("gpu", &start));
        assert!(!t.take_report("gpu", &report(&t, 1, "started", "w2:p3", "B")));
        assert!(t.take_report("gpu", &report(&t, 1, "started", "w2:p3", "A")));
        assert!(!t.take_report("gpu", &finish));
        t.execution.finish();
        assert!(!t.take_report("gpu", &finish));
        t.target = None;
        t.execution.start(0, 15, "导入接口", "联调");
        assert!(t.take_report("lab", &report(&t, 1, "started", "w2:p3", "B")));
        assert_eq!(t.destination().unwrap().server, "lab");
        assert!(!t.wants_remote("gpu"));
    }
}
