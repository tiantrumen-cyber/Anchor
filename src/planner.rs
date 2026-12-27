//! Local scheduling suggestions. Only explicit user actions update the timeline.
use crate::model::{Board, Task};
use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashSet},
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Timeline {
    dates: BTreeMap<u64, Dates>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Dates {
    created: String,
    advanced: String,
    asked: String,
    reported: String,
    // Dates alone cannot tell which of two actions happened last today.
    pending: bool,
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn age(date: &str, now: NaiveDate) -> i64 {
    date.parse::<NaiveDate>()
        .map_or(0, |d| (now - d).num_days().max(0))
}

fn learning(t: &Task) -> bool {
    ["学习", "自学", "课程"]
        .iter()
        .any(|s| t.project.contains(s) || t.title.contains(s))
}

fn hold(t: &Task) -> Option<&'static str> {
    let s = t.status.trim().to_ascii_lowercase();
    if ["待验收", "待审核", "待确认", "待复核", "等待我"]
        .iter()
        .any(|x| s.contains(x))
    {
        return None;
    }
    if (s.contains("codex") || s.contains("ai "))
        && [
            "处理中",
            "正在",
            "执行中",
            "运行中",
            "排查中",
            "进行中",
            "工作中",
            "生成中",
            "修复中",
        ]
        .iter()
        .any(|x| s.contains(x))
    {
        return Some("等工具返回结果，再核对证据和完成条件");
    }
    if [
        "等待",
        "阻塞",
        "受阻",
        "暂停",
        "搁置",
        "待回复",
        "待反馈",
        "排查中",
        "等回复",
        "等对方",
        "等 codex",
        "waiting",
        "blocked",
    ]
    .iter()
    .any(|x| s.contains(x))
    {
        return Some("核对依赖和下次跟进时间");
    }
    None
}

fn action(t: &Task) -> &str {
    if !t.next.trim().is_empty() {
        return t.next.trim();
    }
    t.steps
        .iter()
        .find(|s| !s.done && !s.text.trim().is_empty())
        .map_or("明确本轮要交付的结果和验收条件", |s| {
            s.text.trim()
        })
}

impl Timeline {
    fn entry(&mut self, id: u64) -> &mut Dates {
        self.dates.entry(id).or_insert_with(|| Dates {
            created: today().to_string(),
            ..Default::default()
        })
    }

    pub fn register(&mut self, b: &Board) {
        let ids: HashSet<_> = b.tasks.iter().map(|t| t.id).collect();
        self.dates.retain(|id, _| ids.contains(id));
        for id in ids {
            self.entry(id);
        }
    }

    pub fn pending(&self, id: u64) -> bool {
        self.dates.get(&id).is_some_and(|d| d.pending)
    }
    pub fn asked(&mut self, id: u64) {
        let d = self.entry(id);
        d.asked = today().to_string();
        d.pending = true;
    }

    pub fn reported(&mut self, id: u64) {
        let d = self.entry(id);
        d.reported = today().to_string();
        d.pending = false;
    }

    pub fn advanced(&mut self, id: u64) {
        self.entry(id).advanced = today().to_string();
    }

    pub fn describe(&self, id: u64) -> String {
        let Some(d) = self.dates.get(&id) else {
            return "尚未登记".into();
        };
        let mut parts = vec![format!("登记 {}", d.created)];
        for (label, date) in [
            ("最近确认", &d.advanced),
            ("领导询问", &d.asked),
            ("已汇报", &d.reported),
        ] {
            if !date.is_empty() {
                parts.push(format!("{label} {date}"));
            }
        }
        if d.pending {
            parts.push("待回应".into());
        }
        parts.join(" · ")
    }

    fn priority(&self, t: &Task, b: &Board, now: NaiveDate) -> (i64, String) {
        let dates = self.dates.get(&t.id);
        let idle = dates.map_or(0, |d| {
            age(
                if d.advanced.is_empty() {
                    &d.created
                } else {
                    &d.advanced
                },
                now,
            )
        });
        let mut reasons = Vec::new();
        let mut score = idle.min(7);
        if let Some(d) = dates.filter(|d| d.pending) {
            score += 30 + age(&d.asked, now).min(7);
            reasons.push(format!("领导于 {} 询问，尚未汇报", d.asked));
        }
        if t.status.contains("验收") || t.status.contains("待复核") {
            score += 10;
            reasons.push("可验收阶段成果".into());
        }
        if t.id == b.current {
            score += 3;
            reasons.push("延续当前重点".into());
        }
        if idle >= 2 {
            reasons.push(format!("已有 {idle} 天未确认进展"));
        }
        if learning(t) {
            score += 1;
            reasons.push("安排一段学习，留下可复用的笔记或实验结果".into());
        }
        if reasons.is_empty() {
            reasons.push("当前可以推进".into());
        }
        (score, reasons.join("，"))
    }

    fn ranked<'a>(&self, b: &'a Board, today_only: bool) -> Vec<(&'a Task, i64, String)> {
        let now = today();
        let mut rows: Vec<_> = b
            .tasks
            .iter()
            .filter(|t| !t.done && t.today == today_only && hold(t).is_none())
            .map(|t| {
                let (score, why) = self.priority(t, b, now);
                (t, score, why)
            })
            .collect();
        rows.sort_by_key(|row| Reverse(row.1));
        rows
    }

    pub fn recommendation(&self, b: &Board) -> Option<u64> {
        self.ranked(b, true).first().map(|row| row.0.id)
    }

    pub fn plan(&self, b: &Board) -> String {
        let count = b.tasks.iter().filter(|t| t.today && !t.done).count();
        let mut out = format!("{} · 今日计划（已安排 {count} 项）", today());
        if count > 4 {
            out.push_str(&format!(
                "\n建议并行 3～4 项，先移出至少 {} 项。",
                count - 4
            ));
        }
        let rows = self.ranked(b, true);
        if let Some((first, _, reason)) = rows.first() {
            out.push_str(&format!(
                "\n\n先做「{}」\n{}\n下一步：{}",
                first.title,
                reason,
                action(first)
            ));
            if let Some(step) = first
                .steps
                .iter()
                .find(|s| !s.done && !s.text.trim().is_empty() && s.text.trim() != action(first))
            {
                out.push_str(&format!("\n检查点：{}", step.text));
            }
            for (t, _, _) in rows.iter().skip(1).take(3) {
                out.push_str(&format!("\n随后 · {}：{}", t.title, action(t)));
            }
        } else {
            out.push_str("\n\n今天暂无可直接推进的任务。");
            if let Some((t, _, _)) = self.ranked(b, false).first() {
                out.push_str(&format!("可在调整计划中选入「{}」。", t.title));
            }
        }
        for t in b.tasks.iter().filter(|t| t.today && !t.done) {
            if let Some(advice) = hold(t) {
                out.push_str(&format!("\n跟进 · {}（{}）：{}", t.title, t.status, advice));
                if self.dates.get(&t.id).is_some_and(|d| d.pending) {
                    out.push_str("，先向领导同步阻塞原因");
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_day_order_and_serialization() {
        let mut b = Board::seed();
        b.tasks[1].status = "进行中".into();
        let mut log = Timeline::default();
        log.register(&b);
        log.asked(2);
        log.advanced(2);
        assert_eq!(log.recommendation(&b), Some(2));
        log.reported(2);
        assert_eq!(log.recommendation(&b), Some(1));
        log.asked(2);
        let restored: Timeline =
            serde_json::from_str(&serde_json::to_string(&log).unwrap()).unwrap();
        assert_eq!(restored.recommendation(&b), Some(2));
        assert!(restored.describe(2).contains("最近确认"));
    }

    #[test]
    fn waiting_and_background_work_are_followups() {
        let mut b = Board::seed();
        b.tasks[0].done = true;
        b.tasks[2].status = "Codex 执行中".into();
        let mut log = Timeline::default();
        log.asked(3);
        assert_eq!(log.recommendation(&b), None);
        assert!(log.plan(&b).contains("阻塞原因"));
        b.tasks[2].status = "Codex 已返回，待验收".into();
        assert_eq!(log.recommendation(&b), Some(3));
    }

    #[test]
    fn older_learning_task_and_limit() {
        let mut b = Board::seed();
        for t in &mut b.tasks {
            t.today = true;
        }
        b.tasks[4].project = "学习".into();
        let mut log = Timeline::default();
        log.register(&b);
        log.entry(5).created = (today() - chrono::Duration::days(6)).to_string();
        log.register(&b);
        assert_eq!(log.recommendation(&b), Some(5));
        let plan = log.plan(&b);
        assert!(plan.contains("学习") && plan.contains("移出至少 1 项"));
        log.advanced(5);
        assert_eq!(log.recommendation(&b), Some(1));
        b.tasks.pop();
        log.register(&b);
        assert!(!log.dates.contains_key(&5));
    }
}
