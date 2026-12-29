//! Editable local playbooks. User changes are only written on explicit save.
use eframe::egui;
use std::{fs, io::Write, path::Path};
const RULES: &[(&str, &str, &[&str])] = &[
    (
        "通用",
        "按已有证据决定起点，标明待确认条件。仅拆分有独立产出或决策的步骤。",
        &[],
    ),
    (
        "客户反馈",
        "明确对方诉求和时限。将已验证结论和待确认事项分开，给出可对外回复的内容。",
        &["客户", "反馈", "客诉", "答复"],
    ),
    (
        "问题排查",
        "先核对版本、复现条件和现有证据。已定位时从验证开始，修复后检查回归，注明需要的设备。",
        &[
            "排查", "黑屏", "异常", "崩溃", "定位", "故障", "bug", "报错", "失败",
        ],
    ),
    (
        "技术调研",
        "明确要做的决策，统一比较标准，标出证据来源、局限和最小验证方法。",
        &["调研", "比较", "评估", "选型", "对比", "可行性"],
    ),
    (
        "测试验证",
        "确认基线、环境和通过标准。复用已有测试记录，按风险补测并列出未覆盖范围。",
        &["测试", "验证", "回归", "复测"],
    ),
    (
        "开发与修复",
        "先核对需求和现有实现，按可验证的改动拆分，补充必要测试和交付说明。",
        &[
            "实现", "适配", "修复", "开发", "编译", "优化", "发布", "新增",
        ],
    ),
    (
        "汇报整理",
        "按读者和决策目标组织结论。引用已核实的结果，注明阻塞、影响和所需支持。",
        &["周报", "日报", "汇报", "整理", "总结"],
    ),
];
pub fn classify(raw: &str) -> String {
    let lower = raw.to_lowercase();
    RULES
        .iter()
        .find(|r| r.2.iter().any(|k| lower.contains(k)))
        .unwrap_or(&RULES[0])
        .0
        .into()
}
fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 48
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}
fn folder(root: &Path) -> std::io::Result<std::path::PathBuf> {
    let dir = root.join("preferences");
    if dir.is_symlink() {
        return Err(std::io::Error::other("偏好目录不能是链接"));
    }
    fs::create_dir_all(&dir)?;
    for (name, rule, _) in RULES {
        let file = dir.join(format!("{name}.md"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(file)
        {
            Ok(mut f) => writeln!(f, "# {name}\n\n{rule}")?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Ok(dir)
}
pub fn categories(root: &Path) -> Vec<String> {
    let mut v = vec![];
    if let Ok(dir) = folder(root) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            if let Some(name) = e
                .file_name()
                .to_str()
                .and_then(|s| s.strip_suffix(".md"))
                .filter(|s| valid(s))
            {
                v.push(name.to_owned());
            }
        }
    }
    v.sort();
    v
}
fn path(root: &Path, name: &str) -> Result<std::path::PathBuf, String> {
    if !valid(name) {
        return Err("类型名请使用文字、数字、横线或下划线".into());
    }
    let file = folder(root)
        .map_err(|e| e.to_string())?
        .join(format!("{name}.md"));
    if file.is_symlink() {
        return Err("偏好文件不能是链接".into());
    }
    Ok(file)
}
fn read(root: &Path, name: &str) -> Result<String, String> {
    let f = path(root, name)?;
    if f.metadata().map_err(|e| e.to_string())?.len() > 16384 {
        return Err(format!("{name}.md 超过 16 KB，请精简"));
    }
    fs::read_to_string(f).map_err(|e| e.to_string())
}
pub fn load(root: &Path, name: &str) -> Result<String, String> {
    let mut content = read(root, "通用")?;
    if name != "通用" {
        content.push('\n');
        content.push_str(&read(root, name)?);
    }
    Ok(content)
}
pub fn save(root: &Path, name: &str, old: Option<&str>, value: &str) -> Result<(), String> {
    let file = path(root, name)?;
    if value.len() > 16384 {
        return Err("偏好文件最多 16 KB".into());
    }
    if let Some(previous) = old {
        if read(root, name)? != previous {
            return Err("文件已变化，请重新加载后再编辑".into());
        }
        let temp = file.with_extension(format!(
            "{}-{}.tmp",
            std::process::id(),
            chrono::Utc::now().timestamp_micros()
        ));
        let mut out = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        let result = out.write_all(value.as_bytes()).and_then(|_| out.sync_all());
        drop(out);
        result.and_then(|_| fs::rename(&temp, file)).map_err(|e| {
            let _ = fs::remove_file(temp);
            e.to_string()
        })
    } else {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(file)
            .and_then(|mut f| f.write_all(value.as_bytes()))
            .map_err(|e| e.to_string())
    }
}
pub fn remember(root: &Path, name: &str, rule: &str) -> Result<String, String> {
    let old = read(root, name)?;
    let entry = format!("- {}", rule.trim());
    if !old.lines().any(|s| s == entry) {
        save(
            root,
            name,
            Some(&old),
            &format!("{}\n{}\n", old.trim_end(), entry),
        )?;
    }
    Ok(format!("已记入 {name}.md"))
}
#[derive(Default)]
pub struct Editor {
    names: Vec<String>,
    name: String,
    original: Option<String>,
    body: String,
    message: String,
    pending_name: Option<String>,
}
impl Editor {
    pub(crate) fn is_confirming(&self) -> bool {
        self.pending_name.is_some()
    }
    pub(crate) fn has_unsaved(&self) -> bool {
        match &self.original {
            Some(old) => self.body != *old,
            None => !self.name.trim().is_empty() || !self.body.trim().is_empty(),
        }
    }
    fn choose(&mut self, root: &Path, name: String) {
        if self.has_unsaved() {
            self.pending_name = Some(name);
        } else if name.is_empty() {
            self.name.clear();
            self.original = None;
            self.body.clear();
            self.message.clear();
        } else {
            self.open(root, name);
        }
    }
    fn discard_and_switch(&mut self, root: &Path) {
        if let Some(next) = self.pending_name.take() {
            self.original = None;
            self.body.clear();
            self.name.clear();
            if !next.is_empty() {
                self.open(root, next);
            }
        }
    }
    fn open(&mut self, root: &Path, name: String) {
        self.original = match read(root, &name) {
            Ok(s) => Some(s),
            Err(e) => {
                self.message = e;
                return;
            }
        };
        self.body = self.original.clone().unwrap_or_default();
        self.name = name;
        self.message.clear();
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, root: &Path) {
        if self.names.is_empty() {
            self.names = categories(root);
            self.open(root, "通用".into());
        }
        ui.label("通用规则适用于所有工作。添加工作时还会加载所选类型的 Markdown 文件。");
        ui.horizontal_wrapped(|ui| {
            for n in self.names.clone() {
                if crate::theme::choice(ui, self.name == n, &n).clicked() {
                    if self.name != n {
                        self.choose(root, n);
                    }
                }
            }
            if crate::dialogs::secondary(ui, "新建类型") {
                self.choose(root, String::new());
            }
        });
        if self.original.is_none() {
            ui.add_sized(
                [ui.available_width(), 40.],
                egui::TextEdit::singleline(&mut self.name).margin(egui::Margin::symmetric(14, 9)),
            );
        }
        ui.add(
            egui::TextEdit::multiline(&mut self.body)
                .desired_width(f32::INFINITY)
                .desired_rows(4)
                .margin(12),
        );
        if crate::dialogs::primary(ui, "保存类型偏好") {
            match save(root, &self.name, self.original.as_deref(), &self.body) {
                Ok(()) => {
                    self.names = categories(root);
                    self.original = Some(self.body.clone());
                    self.message = format!("已保存 {}.md", self.name);
                }
                Err(e) => self.message = e,
            }
        }
        ui.label(&self.message);
        if self.pending_name.is_some() {
            let modal =
                egui::Modal::new(egui::Id::new("discard-type-preference")).show(ui.ctx(), |ui| {
                    ui.heading("放弃未保存的类型偏好？");
                    ui.label("切换前可以返回继续编辑或保存。");
                    ui.horizontal(|ui| {
                        if crate::dialogs::secondary(ui, "继续编辑") {
                            self.pending_name = None;
                        }
                        if crate::dialogs::danger(ui, "放弃并切换") {
                            self.discard_and_switch(root);
                        }
                    });
                });
            if modal.should_close() {
                self.pending_name = None;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_type_requires_explicit_discard() {
        let root = std::env::temp_dir().join(format!("pref-switch-{}", std::process::id()));
        let mut editor = Editor::default();
        editor.open(&root, "通用".into());
        editor.body.push_str("\n未保存的修改");
        editor.choose(&root, "技术调研".into());
        assert_eq!(editor.name, "通用");
        assert!(editor.has_unsaved() && editor.pending_name.is_some());
        editor.pending_name = None;
        assert!(editor.body.contains("未保存的修改"));
        editor.choose(&root, "技术调研".into());
        editor.discard_and_switch(&root);
        assert_eq!(editor.name, "技术调研");
        assert!(!editor.has_unsaved());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn preference_scope() {
        let dir = std::env::temp_dir().join(format!("pref-{}", std::process::id()));
        let name = classify("分析 HDMI 黑屏");
        assert_eq!(name, "问题排查");
        let old = read(&dir, &name).unwrap();
        save(&dir, &name, Some(&old), "复测板卡").unwrap();
        assert!(save(&dir, &name, Some(&old), "覆盖").is_err());
        assert!(load(&dir, &name).unwrap().contains("复测板卡"));
        assert!(!load(&dir, "技术调研").unwrap().contains("复测板卡"));
        assert!(load(&dir, "../foo").is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
