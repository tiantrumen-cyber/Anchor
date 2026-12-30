//! One editable Markdown notebook per work item, with an Anchor-maintained section.
use crate::{Board, Task, storage::publish};
use eframe::egui;
use std::{
    fs,
    path::{Path, PathBuf},
};
const MARK: &str = "<!-- anchor:auto -->";
const HEADER: &str = "# 我的笔记";
fn file(root: &Path, id: u64) -> Result<PathBuf, String> {
    let dir = root.join("tasks");
    let path = dir.join(format!("{id}.md"));
    if dir.is_symlink() || path.is_symlink() {
        return Err("上下文文档不能使用链接".into());
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    Ok(path)
}
fn notes(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(s) => {
            let (head, _) = s
                .split_once(MARK)
                .ok_or("上下文文档缺少自动区标记，已保留原文件，请恢复 <!-- anchor:auto -->")?;
            Ok(head
                .trim_start_matches('\u{feff}')
                .trim_end()
                .strip_prefix(HEADER)
                .unwrap_or(head)
                .trim()
                .to_owned())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.to_string()),
    }
}
fn scoped_notes(path: &Path, task: &Task) -> Result<String, String> {
    if !task.notebook_scope.is_empty() {
        if task.notebook_scope.len() > 128
            || !task
                .notebook_scope
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err("任务文档标识无效。".into());
        }
        match fs::read_to_string(path) {
            Ok(text) => {
                let marker = format!("<!-- anchor:scope:{} -->", task.notebook_scope);
                if !text
                    .split_once(MARK)
                    .is_some_and(|(_, auto)| auto.lines().any(|line| line == marker))
                {
                    return Err("任务文档不属于当前工作区，已停止读取，请检查归档。".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
            Err(e) => return Err(e.to_string()),
        }
    }
    notes(path)
}
fn write(path: &Path, t: &Task, note: &str) -> Result<(), String> {
    if note.contains(MARK) {
        return Err("笔记包含保留标记".into());
    }
    let mut doc = format!(
        "{HEADER}\n\n{note}\n\n{MARK}\n{}\n# {}\n\n以下内容由 Anchor 更新。请把个人补充写在顶部。\n\n{} · {}\n\n{}\n\n## 长期记忆\n\n{}\n\n## 计划\n\n下一步 · {}\n\n汇报节点 · {}\n\n",
        if t.notebook_scope.is_empty() {
            String::new()
        } else {
            format!("<!-- anchor:scope:{} -->\n", t.notebook_scope)
        },
        t.title,
        t.category,
        t.status,
        t.why,
        t.memory,
        t.next,
        t.report_at
    );
    for step in &t.steps {
        doc.push_str(&format!(
            "- [{}] {}\n  {}\n",
            if step.done { "x" } else { " " },
            step.text,
            step.detail
        ));
    }
    for later in &t.later {
        doc.push_str(&format!("- 后续 · {later}\n"));
    }
    doc.push_str("\n## 原始方案与调整记录\n");
    for entry in &t.plan_history {
        doc.push_str(&format!("\n{entry}\n"));
    }
    doc.push_str("\n## 工作记录\n");
    for (i, (q, a)) in t.context.iter().enumerate() {
        doc.push_str(&format!("\n### 记录 {}\n\n{q}\n\n{a}\n", i + 1));
    }
    if fs::read(path).is_ok_and(|old| old == doc.as_bytes()) {
        return Ok(());
    }
    publish(path, doc.as_bytes()).map_err(|e| format!("上下文文档保存失败 · {e}"))
}
fn archive(root: &Path, path: &Path, id: u64) -> Result<(), String> {
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(());
    }
    let dir = root.join("tasks/archive");
    if dir.is_symlink() {
        return Err("归档目录不能使用链接".into());
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(format!(
        "{}-{}.md",
        id,
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ));
    if dest.exists() {
        return Err("文档归档目标已存在，请重试。".into());
    }
    fs::rename(path, dest).map_err(|e| format!("文档归档失败 · {e}"))
}
pub fn sync(root: &Path, old: &Board, new: &Board, replace: bool) -> Result<(), String> {
    for t in &old.tasks {
        if replace || !new.tasks.iter().any(|x| x.id == t.id) {
            let path = file(root, t.id)?;
            if path.try_exists().map_err(|e| e.to_string())? {
                if replace {
                    archive(root, &path, t.id)?;
                } else {
                    fs::remove_file(path).map_err(|e| format!("工作已移除，文档删除失败 · {e}"))?;
                }
            }
        }
    }
    for t in &new.tasks {
        if !replace && old.tasks.iter().any(|x| x == t) {
            continue;
        }
        let path = file(root, t.id)?;
        if replace {
            archive(root, &path, t.id)?;
        }
        let note = if replace {
            String::new()
        } else {
            scoped_notes(&path, t)?
        };
        write(&path, t, &note)?;
    }
    Ok(())
}
pub fn recall(root: &Path, t: &Task, message: &str) -> Result<String, String> {
    let note = scoped_notes(&file(root, t.id)?, t)?;
    let older = &t.context[..t.context.len().saturating_sub(8)];
    let query = message
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<Vec<_>>();
    let tokens = query
        .windows(2)
        .take(96)
        .map(|x| x.iter().collect::<String>())
        .collect::<std::collections::HashSet<_>>();
    let mut ranked = older
        .iter()
        .enumerate()
        .filter_map(|(i, (q, a))| {
            let text = format!("{q}\n{a}");
            let lower = text.to_lowercase();
            let score = tokens.iter().filter(|w| lower.contains(w.as_str())).count();
            (score > 0 || i < 2).then_some((score, i, text))
        })
        .collect::<Vec<_>>();
    ranked.sort_by_key(|(score, i, _)| std::cmp::Reverse((*score, *i)));
    let prior = ranked
        .into_iter()
        .take(4)
        .map(|(_, i, s)| (i + 1, s.chars().take(650).collect::<String>()))
        .collect::<Vec<_>>();
    let rules = if t.category.is_empty() {
        String::new()
    } else {
        crate::preferences::load(root, &t.category)?
    };
    Ok(serde_json::json!({"个人笔记":note.chars().take(4000).collect::<String>(),"任务记忆":t.memory.chars().take(4000).collect::<String>(),"相关早期记录":prior,"类型偏好":rules}).to_string())
}
#[derive(Clone, Default)]
struct Edit {
    original: String,
    text: String,
    status: String,
}
pub fn editor(ui: &mut egui::Ui, root: &Path, t: &Task) {
    ui.push_id((t.id, &t.notebook_scope), |ui| {
        ui.collapsing("任务上下文 · 笔记与历史", |ui| {
            let path = match file(root, t.id) {
                Ok(p) => p,
                Err(e) => {
                    ui.label(e);
                    return;
                }
            };
            ui.label(path.display().to_string());
            ui.label("后续讨论会参考个人笔记前 4000 字、任务记忆和相关历史。");
            let id = ui.id().with("notes");
            let mut state = ui.data(|d| d.get_temp::<Edit>(id));
            if state.is_none() || ui.button("重新读取文档").clicked() {
                match scoped_notes(&path, t) {
                    Ok(text) => {
                        state = Some(Edit {
                            original: text.clone(),
                            text,
                            ..Default::default()
                        })
                    }
                    Err(e) => {
                        ui.label(e);
                        return;
                    }
                }
            }
            let mut e = state.unwrap();
            if ui
                .add(
                    egui::TextEdit::multiline(&mut e.text)
                        .desired_width(f32::INFINITY)
                        .hint_text(
                            egui::RichText::new("补充长期约束、已确认的结论或需要记住的细节")
                                .color(crate::theme::HINT),
                        ),
                )
                .changed()
            {
                e.status.clear();
            }
            if ui.button("保存笔记").clicked() {
                e.status = match scoped_notes(&path, t) {
                    Ok(n) if n == e.original => match write(&path, t, e.text.trim()) {
                        Ok(()) => {
                            e.original = e.text.trim().into();
                            "已保存".into()
                        }
                        Err(msg) => msg,
                    },
                    Ok(_) => "文件已变化，请先复制修改再重新读取".into(),
                    Err(msg) => msg,
                };
            }
            ui.label(&e.status);
            ui.data_mut(|d| d.insert_temp(id, e));
            if !t.memory.is_empty() {
                ui.label(&t.memory);
            }
            ui.collapsing(format!("全部记录 · {}", t.context.len()), |ui| {
                egui::ScrollArea::vertical()
                    .max_height(240.)
                    .show(ui, |ui| {
                        for (q, a) in t.context.iter().rev() {
                            ui.strong(q);
                            ui.label(a);
                            ui.separator();
                        }
                    });
            });
        });
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn durable_scoped_history() {
        let root = std::env::temp_dir().join(format!("task-notes-{}", std::process::id()));
        let mut b = Board::default();
        let mut t = Task {
            id: 42,
            title: "显示".into(),
            ..Default::default()
        };
        for i in 0..18 {
            t.context.push((
                format!("第{i}次"),
                if i == 5 {
                    "黑屏时序已确认".into()
                } else {
                    "讨论".into()
                },
            ));
        }
        b.tasks.push(t.clone());
        b.tasks.push(Task {
            id: 84,
            ..Default::default()
        });
        sync(&root, &Board::default(), &b, false).unwrap();
        let p = file(&root, 42).unwrap();
        write(&p, &t, "只用板卡 A17").unwrap();
        let mut next = b.clone();
        next.tasks[0].memory = "等待复测".into();
        sync(&root, &b, &next, false).unwrap();
        let r = recall(&root, &next.tasks[0], "黑屏").unwrap();
        for s in ["A17", "等待复测", "时序已确认"] {
            assert!(r.contains(s));
        }
        assert!(
            !recall(&root, &next.tasks[1], "黑屏")
                .unwrap()
                .contains("A17")
        );
        sync(&root, &next, &Board::default(), false).unwrap();
        assert!(!p.exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn replacement_archives_same_id_and_orphan_notes_without_inheriting_them() {
        let root = std::env::temp_dir().join(format!("task-import-{}", std::process::id()));
        let old = Board {
            tasks: vec![Task {
                id: 42,
                title: "旧工作".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        sync(&root, &Board::default(), &old, false).unwrap();
        write(&file(&root, 42).unwrap(), &old.tasks[0], "旧工作私有笔记").unwrap();
        let orphan = Task {
            id: 84,
            title: "遗留工作".into(),
            ..Default::default()
        };
        write(&file(&root, 84).unwrap(), &orphan, "遗留私有笔记").unwrap();
        let imported = Board {
            tasks: vec![
                Task {
                    id: 42,
                    title: "新工作".into(),
                    notebook_scope: "import-new-42".into(),
                    ..Default::default()
                },
                Task {
                    id: 84,
                    title: "另一新工作".into(),
                    notebook_scope: "import-new-84".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert!(scoped_notes(&file(&root, 42).unwrap(), &imported.tasks[0]).is_err());
        sync(&root, &old, &imported, true).unwrap();
        for t in &imported.tasks {
            assert!(
                scoped_notes(&file(&root, t.id).unwrap(), t)
                    .unwrap()
                    .is_empty()
            );
        }
        let archives: Vec<_> = fs::read_dir(root.join("tasks/archive"))
            .unwrap()
            .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
            .collect();
        assert!(archives.iter().any(|s| s.contains("旧工作私有笔记")));
        assert!(archives.iter().any(|s| s.contains("遗留私有笔记")));
        fs::remove_dir_all(root).unwrap();
    }
}
