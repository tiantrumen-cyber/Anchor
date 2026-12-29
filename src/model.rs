//! Domain values shared by UI, local persistence and integrations.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Board {
    pub tasks: Vec<Task>,
    pub events: Vec<Event>,
    pub current: u64,
    pub projects: Vec<String>,
    pub memory: String,
    pub vault: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Task {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notebook_scope: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plan_history: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub memory: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<crate::link::Target>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context: Vec<(String, String)>,
    #[serde(default)]
    pub execution: crate::execution::Execution,
    #[serde(default)]
    pub report_at: String,
    pub id: u64,
    pub title: String,
    pub project: String,
    pub why: String,
    pub next: String,
    pub status: String,
    pub steps: Vec<Step>,
    pub later: Vec<String>,
    pub done: bool,
    pub today: bool,
    pub session: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Step {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delegate: Option<bool>,
    pub text: String,
    pub detail: String,
    pub done: bool,
}
impl Task {
    pub(crate) fn plan_snapshot(&self) -> String {
        let steps = self
            .steps
            .iter()
            .map(|s| {
                if s.detail.trim().is_empty() {
                    format!("- {}", s.text)
                } else {
                    format!("- {}\n  {}", s.text, s.detail.replace('\n', "\n  "))
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!("目标：{}\n{}", self.title, steps)
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Event {
    pub date: String,
    pub text: String,
}
impl Board {
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        for task in &self.tasks {
            if task.id == 0 || !ids.insert(task.id) || task.id == u64::MAX {
                return Err(format!("无效或重复的任务编号 {}", task.id));
            }
            if task.title.trim().is_empty() {
                return Err(format!("任务 {} 缺少标题", task.id));
            }
        }
        if self.current != 0 && !ids.contains(&self.current) {
            return Err("找不到当前任务，请检查任务编号".into());
        }
        Ok(())
    }

    pub fn record(&mut self, text: String) {
        self.events.push(Event {
            date: chrono::Local::now().date_naive().to_string(),
            text,
        });
    }

    #[cfg(any(test, feature = "qa"))]
    pub fn seed() -> Self {
        let step = |text: &str, detail: &str| Step {
            delegate: None,
            text: text.into(),
            detail: detail.into(),
            done: false,
        };
        let task = |id: u64, title: &str, project: &str, status: &str| Task {
            id,
            title: title.into(),
            project: project.into(),
            status: status.into(),
            today: id <= 3,
            ..Default::default()
        };
        let board=Self {
            current:1,
            projects:["客户端","演示应用","服务性能","界面适配","工具集"].map(String::from).to_vec(),
            memory:"每天优先完成一件有价值的事。并行 3～4 项，超出再提醒。先验证当前阶段，方案细节留到下一轮。数据整理可以先交给 Codex，正式进度由我确认。".into(),
            tasks:vec![
                Task{
                    why:"首轮数据已采集，例会前需要一份摘要。".into(),
                    next:"让 Codex 汇总数据，标出新版发布后要复测的项目。".into(),
                    steps:vec![step("汇总已有测试数据","关联原始测试会话，保留版本和配置"),step("标注复测项","核对受缓存影响的数据"),step("写出阶段结论","说清已有结果、局限和下一步")],
                    later:vec!["并发测试｜单独安排实机验证".into(),"缓存优化复测｜等服务端新版本发布".into()],
                    ..task(1,"整理首轮响应时间测试结果","服务性能","待整理")
                },
                Task{
                    why:"正在与服务端同事联调导入接口。".into(),
                    next:"等 服务端同事回复后，再做下一轮实机验证。".into(),
                    steps:vec![step("验证对方提供的应用","记录版本和设备状态"),step("整理并反馈日志","说明结果和复现步骤")],
                    ..task(2,"客户端 · 接口联调","客户端","等待回复")
                },
                Task{
                    why:"下载、安装和聊天流程中发现 UI 提示异常。".into(),
                    next:"Codex 正在排查安装提示异常，等方案出来再验收。".into(),
                    steps:vec![step("确认问题原因","对照设备上的复现步骤"),step("审查修复方案","确认改动范围和回归用例")],
                    ..task(3,"演示应用 · 安装流程","演示应用","AI 排查中")
                },
                Task{next:"梳理驱动和接口依赖。".into(),..task(4,"接入测试环境","收件箱","待安排")},
                Task{next:"确认第一批支持的浏览器。".into(),..task(5,"兼容性测试","收件箱","待安排")},
            ],..Default::default()
        };

        board
    }
}
