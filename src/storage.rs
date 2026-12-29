//! Local durable snapshot + explicit, human-readable Obsidian interchange.
use crate::model::{Board, Event, Step, Task};
use std::{
    cell::RefCell,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub struct Store {
    root: PathBuf,
    last: RefCell<Option<Vec<u8>>>,
}

fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn lock(root: &Path) -> io::Result<File> {
    fs::create_dir_all(root)?;
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(".write.lock"))?;
    f.try_lock()?;
    Ok(f)
}

/// Flush before publication so a crash can never leave a partial snapshot at the destination.
pub(crate) fn publish(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = File::create_new(&temp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

impl Store {
    pub fn new() -> Self {
        let root = std::env::var_os("ANCHOR_DATA_DIR")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| directories::BaseDirs::new().map(|d| d.data_local_dir().join("Anchor")))
            .unwrap_or_else(|| PathBuf::from(".anchor"));
        Self {
            root,
            last: RefCell::default(),
        }
    }
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn load(&self) -> Result<Option<Board>, String> {
        let raw =
            read(&self.root.join("board.json")).map_err(|e| format!("无法读取本地数据：{e}"))?;
        let board: Option<Board> = raw
            .as_deref()
            .map(serde_json::from_slice)
            .transpose()
            .map_err(|e| format!("数据格式有误，已保留原文件：{e}"))?;
        if let Some(b) = &board {
            b.validate()?;
        }
        self.last.replace(raw);
        Ok(board)
    }

    pub fn save(&self, b: &Board) -> Result<(), String> {
        b.validate()?;
        let _lock = lock(&self.root).map_err(|e| format!("工作区被占用或无法写入：{e}"))?;
        let path = self.root.join("board.json");
        let bytes = serde_json::to_vec_pretty(b).map_err(|e| e.to_string())?;
        let prev = read(&path).map_err(|e| e.to_string())?;
        if prev != *self.last.borrow() {
            return Err("本地文件已在别处更改。请先备份当前内容，重新打开后再编辑。".into());
        }
        if let Some(prev) = prev {
            if prev == bytes {
                return Ok(());
            }
            // A removed work item must not leave its private conversation in a rollback snapshot.
            let mut previous: Board = serde_json::from_slice(&prev).map_err(|e| e.to_string())?;
            previous
                .tasks
                .retain(|old| b.tasks.iter().any(|t| t.id == old.id));
            if !previous.tasks.iter().any(|t| t.id == previous.current) {
                previous.current = 0;
            }
            let backup = serde_json::to_vec_pretty(&previous).map_err(|e| e.to_string())?;
            publish(&self.root.join("board.previous.json"), &backup)
                .map_err(|e| format!("无法保护上一版本：{e}"))?;
        }
        publish(&path, &bytes).map_err(|e| format!("无法保存文件：{e}"))?;
        self.last.replace(Some(bytes));
        Ok(())
    }
}

fn vault_file(board: &Board) -> Result<PathBuf, String> {
    let root = Path::new(board.vault.trim());
    if !root.is_absolute() || !root.is_dir() {
        return Err("请选择现有 Obsidian 仓库或文件夹的绝对路径".into());
    }
    let dir = root.join("Anchor");
    if dir.is_symlink() {
        return Err("请选择普通目录作为 Anchor 同步目录".into());
    }
    Ok(dir.join("工作台.md"))
}

pub fn export(board: &Board) -> Result<String, String> {
    export_to(board, Store::new().root())
}

fn export_to(board: &Board, root: &Path) -> Result<String, String> {
    board.validate()?;
    let path = vault_file(board)?;
    let _lock = lock(root).map_err(|e| e.to_string())?;
    let state = root.join("last-vault.md");
    let bytes = markdown(board).into_bytes();
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    if path.is_symlink() {
        return Err("拒绝写入符号链接".into());
    }
    let old = read(&path).map_err(|e| e.to_string())?;
    if let Some(content) = &old
        && *content != bytes
        && old != read(&state).map_err(|e| e.to_string())?
    {
        return Err("工作台.md 已在外部修改。请先检查并导入，或备份移走该文件。".into());
    }
    publish(&path, &bytes).map_err(|e| format!("无法导出：{e}"))?;
    publish(&state, &bytes).map_err(|e| format!("已导出，但无法保存同步记录：{e}"))?;
    Ok(path.display().to_string())
}

pub fn import(board: &Board) -> Result<Board, String> {
    import_from(board, Store::new().root())
}

fn import_from(board: &Board, root: &Path) -> Result<Board, String> {
    let path = vault_file(board)?;
    let _lock = lock(root).map_err(|e| e.to_string())?;
    let contents =
        fs::read_to_string(path).map_err(|e| format!("读取 Anchor/工作台.md 失败：{e}"))?;
    let mut b = parse(contents.trim_start_matches('\u{feff}'))?;
    b.vault.clone_from(&board.vault);
    b.validate()?;
    publish(&root.join("last-vault.md"), contents.as_bytes()).map_err(|e| e.to_string())?;
    Ok(b)
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}
fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.peek() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                _ => {
                    out.push(c);
                    continue;
                }
            }
            it.next();
        } else {
            out.push(c)
        }
    }
    out
}

fn markdown(board: &Board) -> String {
    let mut out = String::from("# Anchor 工作台\n\n");
    let mut line = |key: &str, value: &str| {
        out.push_str(key);
        if !value.is_empty() {
            out.push(' ');
            out.push_str(&esc(value))
        }
        out.push('\n');
    };
    let mark = |done| if done { "[x]" } else { "[ ]" };
    line("当前任务：", &board.current.to_string());
    line("工作偏好：", &board.memory);
    line("\n## 项目", "");
    for project in &board.projects {
        line("-", project)
    }
    line("\n## 任务", "");
    for t in &board.tasks {
        line("\n###", &t.id.to_string());
        line(&format!("- {}", mark(t.done)), &t.title);
        line("项目：", &t.project);
        line("状态：", &t.status);
        line("今日：", if t.today { "是" } else { "否" });
        line("原因：", &t.why);
        line("下一步：", &t.next);
        line("会话：", &t.session);
        for s in &t.steps {
            line(&format!("- {}", mark(s.done)), &s.text);
            line("  说明：", &s.detail);
            if let Some(allowed) = s.delegate {
                line("  可交给 AI：", if allowed { "是" } else { "否" });
            }
        }
        for later in &t.later {
            line("- 稍后：", later)
        }
    }
    line("\n## 动态", "");
    for e in &board.events {
        line("- 日期：", &e.date);
        line("  内容：", &e.text);
    }
    out
}

fn parse(text: &str) -> Result<Board, String> {
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, s)| !s.trim().is_empty())
        .peekable();
    macro_rules! field {
        ($key:expr) => {{
            let (n, line) = lines.next().ok_or_else(|| format!("缺少字段 {}", $key))?;
            let raw = line
                .strip_prefix($key)
                .ok_or_else(|| format!("第 {} 行应为 {}", n + 1, $key))?;
            unesc(raw.strip_prefix(' ').unwrap_or(raw))
        }};
    }
    macro_rules! heading {
        ($label:literal) => {{
            if !field!($label).is_empty() {
                return Err(format!("无效标题 {}", $label));
            }
        }};
    }
    macro_rules! starts {
        ($p:literal) => {
            lines.peek().is_some_and(|(_, s)| s.starts_with($p))
        };
    }
    macro_rules! checkbox {
        () => {{
            let value = field!("-");
            if let Some(s) = value.strip_prefix("[ ]") {
                (false, s.strip_prefix(' ').unwrap_or(s).to_string())
            } else if let Some(s) = value
                .strip_prefix("[x]")
                .or_else(|| value.strip_prefix("[X]"))
            {
                (true, s.strip_prefix(' ').unwrap_or(s).to_string())
            } else {
                return Err("无法识别任务复选框".into());
            }
        }};
    }
    heading!("# Anchor 工作台");
    let mut b = Board {
        current: field!("当前任务：")
            .trim()
            .parse()
            .map_err(|_| "当前任务须为编号")?,
        memory: field!("工作偏好："),
        ..Default::default()
    };
    heading!("## 项目");
    while starts!("-") {
        b.projects.push(field!("-"))
    }
    heading!("## 任务");
    while starts!("###") {
        let id = field!("###")
            .trim()
            .parse()
            .map_err(|_| "任务编号格式错误")?;
        let (done, title) = checkbox!();
        let mut t = Task {
            id,
            done,
            title,
            project: field!("项目："),
            status: field!("状态："),
            today: match field!("今日：").trim() {
                "是" => true,
                "否" => false,
                _ => return Err("今日须填写是或否".into()),
            },
            why: field!("原因："),
            next: field!("下一步："),
            session: field!("会话："),
            ..Default::default()
        };
        while starts!("- [") {
            let (done, text) = checkbox!();
            t.steps.push(Step {
                text,
                done,
                detail: field!("  说明："),
                delegate: if starts!("  可交给 AI：") {
                    Some(match field!("  可交给 AI：").trim() {
                        "是" => true,
                        "否" => false,
                        _ => return Err("可交给 AI 须填写是或否".into()),
                    })
                } else {
                    None
                },
            });
        }
        while starts!("- 稍后：") {
            t.later.push(field!("- 稍后："))
        }
        b.tasks.push(t)
    }
    heading!("## 动态");
    while lines.peek().is_some() {
        b.events.push(Event {
            date: field!("- 日期："),
            text: field!("  内容："),
        })
    }
    Ok(b)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "anchor-{name}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    #[test]
    fn markdown_is_lossless() {
        let mut b = Board::seed();
        b.tasks[0].session = r"D:\notes\测试".into();
        b.tasks[0].why = "第一行\r\n## 第二行\n\n".into();
        b.memory = " 前后空格  ".into();
        b.tasks[0].steps[0].done = true;
        b.tasks[0].steps[1].delegate = Some(false);
        b.tasks[0].steps[2].delegate = Some(true);
        assert_eq!(parse(&markdown(&b).replace('\n', "\r\n")).unwrap(), b);
        let mut bad = b.clone();
        bad.tasks[0].id = bad.tasks[1].id;
        assert!(bad.validate().is_err());
        assert!(parse("无效文件").is_err());
    }

    #[test]
    fn vault_preserves_manual_edits() {
        let vault = scratch("vault");
        let b = Board {
            vault: vault.display().to_string(),
            ..Board::seed()
        };
        let local = vault.join("local");
        let path = export_to(&b, &local).unwrap();
        let edited = fs::read_to_string(&path)
            .unwrap()
            .replace("待整理", "已整理");
        fs::write(&path, &edited).unwrap();
        assert!(export_to(&b, &local).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), edited);
        let mut imported = import_from(&b, &local).unwrap();
        assert_eq!(imported.tasks[0].status, "已整理");
        imported.record("更新成功".into());
        export_to(&imported, &local).unwrap();
        assert_eq!(import_from(&b, &local).unwrap(), imported);
        fs::remove_dir_all(vault).unwrap();
    }

    #[test]
    fn saves_reload_and_block_stale_writers() {
        let root = scratch("store");
        let store = || Store {
            root: root.clone(),
            last: RefCell::default(),
        };
        let first = store();
        let second = store();
        let mut b = Board::seed();
        assert_eq!(first.load().unwrap(), None);
        first.save(&b).unwrap();
        assert_eq!(second.load().unwrap().unwrap(), b);
        b.tasks.clear();
        b.current = 0;
        first.save(&b).unwrap();
        assert!(second.save(&Board::seed()).is_err());
        assert_eq!(store().load().unwrap().unwrap(), b);
        let path = root.join("board.json");
        fs::write(&path, b"invalid").unwrap();
        assert!(first.load().is_err());
        assert!(first.save(&b).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"invalid");
        fs::remove_dir_all(root).unwrap();
    }
}
