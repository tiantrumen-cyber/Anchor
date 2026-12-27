//! Application services. Providers can suggest changes, never mutate the work board.
use crate::model::{Board, Task};
use chrono::{Datelike, Duration, Local};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
pub fn active(b: &Board) -> Option<&Task> {
    b.tasks
        .iter()
        .find(|t| t.id == b.current && t.today && !t.done)
}
pub fn ready(b: &Board) -> impl Iterator<Item = &Task> {
    b.tasks.iter().filter(|t| t.today && !t.done)
}
pub fn normalize(b: &mut Board) {
    if active(b).is_none() {
        let id = ready(b)
            .find(|t| !t.status.contains("等待") && !t.status.contains("排查"))
            .or_else(|| ready(b).next())
            .map_or(0, |t| t.id);
        b.current = id
    }
}
pub fn prompt(t: &Task) -> String {
    format!(
        "请在当前会话中处理「{}」。\n背景：{}\n本轮目标：{}\n\n完成条件\n{}\n\n暂不展开\n{}\n\n先检查已有材料，保留证据和来源，标明不确定性和待确认事项。不要改动原始数据。完成本阶段后停止，给出简短结论、阻塞点和下一步，等待我验收。",
        t.title,
        t.why,
        t.next,
        t.steps
            .iter()
            .filter(|s| !s.done)
            .map(|s| format!("- {}  {}", s.text, s.detail))
            .collect::<Vec<_>>()
            .join("\n"),
        t.later.join("\n")
    )
}
pub fn report(b: &Board, week: bool) -> String {
    let now = Local::now().date_naive();
    let start = if week {
        now - Duration::days(now.weekday().num_days_from_monday() as i64)
    } else {
        now
    };
    let mut s = format!(
        "# {} · {}\n\n## 已确认进展\n",
        if week { "工作周报" } else { "今日回顾" },
        now
    );
    let mut count = 0;
    for e in &b.events {
        if e.date >= start.to_string() && e.date <= now.to_string() {
            s.push_str(&format!("- {} {}\n", e.date, e.text));
            count += 1
        }
    }
    if count == 0 {
        s.push_str("暂无已确认记录\n")
    }
    s.push_str("\n## 在做与后续安排\n");
    for t in ready(b) {
        s.push_str(&format!("- {}（{}）{}\n", t.title, t.status, t.next));
        for l in &t.later {
            s.push_str(&format!("  - 后续：{l}\n"))
        }
    }
    s
}
pub trait Advisor: Send {
    fn suggest(&self, b: &Board, question: &str) -> Result<String, String>;
}
pub struct LocalAdvisor;
impl Advisor for LocalAdvisor {
    fn suggest(&self, b: &Board, _: &str) -> Result<String, String> {
        let Some(t) = active(b) else {
            return Ok("今天还没有重点。先从收件箱选一项，确定这轮完成条件。".into());
        };
        let checkpoint = t
            .steps
            .iter()
            .find(|s| !s.done)
            .map(|s| s.text.as_str())
            .unwrap_or("核对结果，确认是否结束本轮");
        let mut out = format!(
            "今日重点 · {}\n{}\n\n现在可以做\n{}\n\n下一项检查\n{}",
            t.title, t.why, t.next, checkpoint
        );
        if ready(b).count() > 4 {
            out.push_str("\n\n已超过 4 项并行上限，建议把一项移回收件箱。")
        }
        for x in ready(b).filter(|x| x.id != t.id) {
            out.push_str(&format!("\n\n{} · {}\n{}", x.title, x.status, x.next))
        }
        Ok(out)
    }
}
pub use crate::providers::ChatAdvisor;
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Config {
    pub servers: Vec<String>,
    pub guide_done: bool,
    pub timeline: crate::planner::Timeline,
    pub sync_markdown: bool,
    pub endpoint: String,
    pub protocol: String,
    pub provider: String,
    pub model: String,
    pub inbox: String,
    pub reviewed: Vec<String>,
}
#[derive(Deserialize, Clone, Debug)]
pub struct Update {
    #[serde(default)]
    pub identity: Option<crate::execution::Identity>,
    pub id: String,
    pub task_id: u64,
    pub summary: String,
    pub next: String,
    pub status: String,
}
pub trait ActivitySource {
    fn poll(&self, reviewed: &[String]) -> Result<Vec<Update>, String>;
}
pub struct FileSource(pub PathBuf);
impl ActivitySource for FileSource {
    fn poll(&self, reviewed: &[String]) -> Result<Vec<Update>, String> {
        let mut updates = Vec::new();
        if !self.0.exists() {
            return Ok(updates);
        }
        for e in fs::read_dir(&self.0).map_err(|e| e.to_string())?.flatten() {
            let p = e.path();
            if p.extension() != Some("json".as_ref())
                || !e.file_type().is_ok_and(|x| x.is_file())
                || !e.metadata().is_ok_and(|m| m.len() < 65536)
            {
                continue;
            }
            if let Some(u) = fs::read(p)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Update>(&bytes).ok())
            {
                if !u.id.trim().is_empty()
                    && !reviewed.contains(&u.id)
                    && !updates.iter().any(|a: &Update| a.id == u.id)
                {
                    updates.push(u)
                }
            }
        }
        updates.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(updates)
    }
}
impl Config {
    pub fn source(&self, root: &Path) -> FileSource {
        FileSource(if self.inbox.is_empty() {
            root.join("updates")
        } else {
            PathBuf::from(&self.inbox)
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn next_is_not_completed() {
        let mut b = Board::seed();
        let old = b.current;
        b.tasks.iter_mut().find(|t| t.id == old).unwrap().done = true;
        normalize(&mut b);
        assert_ne!(b.current, old);
        assert_eq!(ready(&b).count(), 2);
    }
    #[test]
    fn proposal_is_read_only() {
        let b = Board::seed();
        let s = LocalAdvisor.suggest(&b, "").unwrap();
        assert!(s.contains(&active(&b).unwrap().title));
        assert!(prompt(active(&b).unwrap()).contains("停止"));
    }
    #[test]
    fn updates_only_once() {
        let dir = std::env::temp_dir().join(format!("anchor-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("test.json");
        fs::write(
            &file,
            r#"{"id":"a","task_id":1,"summary":"ok","next":"verify","status":"ready"}"#,
        )
        .unwrap();
        let plugin = FileSource(dir);
        assert_eq!(plugin.poll(&[]).unwrap().len(), 1);
        assert!(plugin.poll(&["a".into()]).unwrap().is_empty());
        fs::remove_file(file).unwrap();
    }
}
