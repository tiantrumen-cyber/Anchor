use super::*;

#[cfg(test)]
mod tests;

use crate::theme::{INK, LINE, MUTED, PALE, RUST, TEAL, TINT, WHITE};

fn strong(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Name("Bold".into())))
        .color(INK)
}
fn note(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).size(14.).color(MUTED));
}
fn section(ui: &mut Ui, text: impl Into<String>) {
    ui.add_space(8.);
    ui.label(strong(text, 18.));
}
fn rule(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, (1., LINE));
}
fn focus_ring(ui: &Ui, r: &Response) {
    if r.has_focus() {
        ui.painter().rect_stroke(
            r.rect.expand(2.),
            10,
            Stroke::new(2_f32, TEAL),
            StrokeKind::Outside,
        );
        if r.gained_focus() && !ui.clip_rect().contains_rect(r.rect.expand(5.)) {
            r.scroll_to_me(Some(Align::Center));
        }
    }
}
fn shade(from: Color32, to: Color32, fraction: f32) -> Color32 {
    let channel = |x: u8, y: u8| (x as f32 * (1. - fraction) + y as f32 * fraction).round() as u8;
    Color32::from_rgb(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
    )
}
fn action(ui: &mut Ui, text: &str, fill: Color32, ink: Color32) -> bool {
    let enabled = ui.is_enabled();
    let solid = fill == TEAL || fill == crate::theme::PRIMARY || fill == RUST || fill == INK;
    let hover = if solid {
        shade(fill, INK, 0.18)
    } else if ink == RUST {
        shade(WHITE, RUST, 0.08)
    } else if fill == TINT {
        TINT
    } else {
        PALE
    };
    let down = if solid {
        shade(fill, INK, 0.36)
    } else {
        shade(hover, ink, 0.12)
    };
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = vec2(if solid { 18. } else { 14. }, 6.);
            let widgets = &mut ui.visuals_mut().widgets;
            for (state, bg) in [
                (&mut widgets.inactive, fill),
                (&mut widgets.hovered, hover),
                (&mut widgets.active, down),
            ] {
                state.weak_bg_fill = if enabled { bg } else { PALE };
                state.expansion = 0.;
                let edge = if !enabled {
                    crate::theme::EDGE
                } else if bg == fill || solid {
                    crate::theme::button_edge(fill)
                } else {
                    MUTED
                };
                state.bg_stroke = if fill == Color32::TRANSPARENT || solid {
                    Stroke::NONE
                } else {
                    Stroke::new(1_f32, edge)
                };
            }
            let text = if solid || fill == TINT {
                strong(text, 15.)
            } else {
                RichText::new(text).size(15.)
            };
            ui.add(
                Button::new(text.color(if enabled { ink } else { MUTED }))
                    .frame(true)
                    .min_size(vec2(44., if solid { 42. } else { 38. }))
                    .corner_radius(22),
            )
        })
        .inner
        .on_hover_cursor(CursorIcon::PointingHand);
    focus_ring(ui, &response);
    #[cfg(test)]
    tests::track(text, &response);
    response.clicked()
}
pub(crate) fn primary(ui: &mut Ui, text: &str) -> bool {
    action(ui, text, crate::theme::PRIMARY, WHITE)
}
pub(crate) fn secondary(ui: &mut Ui, text: &str) -> bool {
    action(ui, text, WHITE, INK)
}
pub(crate) fn quiet(ui: &mut Ui, text: &str) -> bool {
    action(ui, text, Color32::TRANSPARENT, MUTED)
}
pub(crate) fn danger(ui: &mut Ui, text: &str) -> bool {
    action(ui, text, RUST, WHITE)
}

fn input(ui: &mut Ui, edit: TextEdit<'_>) -> Response {
    let response = ui
        .scope(|ui| {
            let v = ui.visuals_mut();
            v.extreme_bg_color = WHITE;
            v.widgets.inactive.bg_stroke = Stroke::new(1_f32, crate::theme::EDGE);
            v.widgets.hovered.bg_stroke = Stroke::new(1_f32, MUTED);
            v.widgets.active.bg_stroke = Stroke::new(1.7_f32, TEAL);
            v.widgets.inactive.corner_radius = 16.into();
            v.widgets.hovered.corner_radius = 16.into();
            v.widgets.active.corner_radius = 16.into();
            v.selection.stroke = Stroke::new(1.5_f32, TEAL);
            ui.add(
                edit.font(FontId::proportional(16.))
                    .text_color(INK)
                    .desired_width(f32::INFINITY),
            )
        })
        .inner;
    if response.gained_focus() && !ui.clip_rect().contains_rect(response.rect) {
        response.scroll_to_me(Some(Align::Center));
    }
    response
}
fn single(ui: &mut Ui, name: &str, s: &mut String, hint: &str, password: bool) -> Response {
    ui.horizontal(|ui| {
        let w = 112_f32.min(ui.available_width() * 0.31);
        let label = ui
            .allocate_ui_with_layout(vec2(w, 42.), Layout::left_to_right(Align::Center), |ui| {
                ui.set_width(w);
                ui.set_min_height(42.);
                ui.add(Label::new(RichText::new(name).size(15.).color(INK)).wrap())
            })
            .inner;
        let r = input(
            ui,
            TextEdit::singleline(s)
                .password(password)
                .margin(Margin::symmetric(12, 10))
                .hint_text(RichText::new(hint).size(15.).color(crate::theme::HINT)),
        )
        .labelled_by(label.id);
        #[cfg(test)]
        tests::track(name, &r);
        r
    })
    .inner
}
pub(crate) fn labeled_field(ui: &mut Ui, name: &str, s: &mut String, hint: &str) -> Response {
    single(ui, name, s, hint, false)
}
pub(crate) fn password_field(ui: &mut Ui, name: &str, s: &mut String, hint: &str) -> Response {
    single(ui, name, s, hint, true)
}
pub(crate) fn field(ui: &mut Ui, name: &str, s: &mut String) {
    labeled_field(ui, name, s, "");
}
pub(crate) fn multi(ui: &mut Ui, s: &mut String, n: usize) {
    multiline(ui, s, n, "");
}
fn multiline(ui: &mut Ui, s: &mut String, n: usize, hint: &str) {
    input(
        ui,
        TextEdit::multiline(s)
            .margin(16)
            .desired_rows(n)
            .hint_text(RichText::new(hint).size(15.).color(crate::theme::HINT)),
    );
}
impl Anchor {
    fn tabs(&mut self, ui: &mut Ui, labels: &[&str]) {
        Frame::new()
            .fill(WHITE)
            .corner_radius(24)
            .inner_margin(5)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    for (n, label) in labels.iter().enumerate() {
                        let active = self.tab == n;
                        let item = ui.scope(|ui| {
                            action(
                                ui,
                                label,
                                if active { INK } else { Color32::TRANSPARENT },
                                if active { WHITE } else { MUTED },
                            )
                        });
                        if item.inner {
                            self.tab = n;
                            self.notice.clear();
                        }
                    }
                })
            });
        ui.add_space(8.);
    }
    pub fn dialog(&mut self, ctx: &Context) {
        let Some(a) = self.panel.clone() else { return };
        let title = match &a {
            Action::Discuss => "与 AI 调整今日计划",
            Action::Plan => "调整今日计划",
            Action::Inbox => "收件箱",
            Action::New => "新任务",
            Action::Edit(_) => "任务详情",
            Action::Prompt => "给 Codex 的提示词",
            Action::Activity => "AI 动态",
            Action::Study => "个人成长",
            Action::Report => "本周汇报",
            Action::Done => "成果记录",
            Action::Project(p) => p.as_str(),
            Action::Settings => "我的工作区",
            Action::Submit => "工作参谋",
            Action::FinishDay => "收工回顾",
            Action::Finish => "结束本轮",
            Action::Clear => "清空工作记录？",
            Action::Import => "导入工作台？",
            _ => return,
        };
        let id = Id::new(("page", std::mem::discriminant(&a), title));
        let page = CentralPanel::default()
            .frame(Frame::NONE.fill(crate::theme::CANVAS))
            .show(ctx, |ui| {
                // Keep dimensions in points. Margin uses i8 and cannot represent wide gutters.
                let outer = ui.available_rect_before_wrap().shrink2(vec2(24., 32.));
                let column = Rect::from_center_size(
                    outer.center(),
                    vec2(
                        outer
                            .width()
                            .min(if a == Action::Settings { 1080. } else { 880. }),
                        outer.height(),
                    ),
                );
                ui.painter()
                    .rect_filled(column.expand2(vec2(18., 12.)), 24, WHITE);
                ui.scope_builder(
                    UiBuilder::new()
                        .id_salt(id)
                        .max_rect(column)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.spacing_mut().item_spacing = vec2(12., 12.);
                        ui.style_mut()
                            .text_styles
                            .insert(TextStyle::Body, FontId::proportional(16.));
                        ui.spacing_mut().button_padding = vec2(14., 6.);
                        ui.visuals_mut().override_text_color = Some(INK);
                        ui.visuals_mut().extreme_bg_color = WHITE;
                        ui.visuals_mut().selection.stroke = Stroke::new(1.5_f32, TEAL);
                        ui.visuals_mut().selection.bg_fill = TINT;
                        ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::new(1_f32, MUTED);
                        ui.visuals_mut().widgets.active.bg_stroke = Stroke::new(1.5_f32, TEAL);
                        ui.visuals_mut().widgets.inactive.bg_stroke =
                            Stroke::new(1_f32, crate::theme::EDGE);
                        ui.visuals_mut().widgets.inactive.corner_radius = 20.into();
                        let close = ui
                            .horizontal(|ui| {
                                ui.allocate_ui_with_layout(
                                    vec2(
                                        ui.available_width()
                                            - if a == Action::Settings { 138. } else { 92. },
                                        44.,
                                    ),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.add(
                                            Label::new(
                                                RichText::new(title)
                                                    .font(FontId::new(
                                                        32.,
                                                        FontFamily::Name("Display".into()),
                                                    ))
                                                    .color(INK),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    quiet(
                                        ui,
                                        if a == Action::Settings {
                                            "返回工作台"
                                        } else {
                                            "关闭"
                                        },
                                    )
                                })
                                .inner
                            })
                            .inner;
                        ui.add_space(4.);
                        if a == Action::Settings {
                            SidePanel::left("settings-navigation")
                                .exact_width(196.)
                                .resizable(false)
                                .show_separator_line(false)
                                .frame(
                                    Frame::new()
                                        .fill(PALE)
                                        .corner_radius(20)
                                        .outer_margin(Margin {
                                            left: 0,
                                            right: 20,
                                            top: 0,
                                            bottom: 0,
                                        })
                                        .inner_margin(10),
                                )
                                .show_inside(ui, |ui| {
                                    ui.label(RichText::new("工作区设置").size(14.).color(MUTED));
                                    ui.add_space(8.);
                                    for (n, label) in
                                        ["工作偏好", "模型服务", "数据管理", "远程连接"]
                                            .iter()
                                            .enumerate()
                                    {
                                        let active = self.tab == n;
                                        let (r, response) = ui.allocate_exact_size(
                                            vec2(ui.available_width(), 40.),
                                            Sense::click(),
                                        );
                                        response.widget_info(|| {
                                            WidgetInfo::labeled(WidgetType::Button, true, *label)
                                        });
                                        if active
                                            || response.hovered()
                                            || response.is_pointer_button_down_on()
                                        {
                                            ui.painter().rect_filled(
                                                r,
                                                14,
                                                if active { TINT } else { WHITE },
                                            );
                                        }
                                        ui.painter().text(
                                            r.left_center() + vec2(12., 0.),
                                            Align2::LEFT_CENTER,
                                            *label,
                                            FontId::proportional(15.),
                                            if active { TEAL } else { MUTED },
                                        );
                                        focus_ring(ui, &response);
                                        #[cfg(test)]
                                        tests::track(label, &response);
                                        if response.clicked() {
                                            self.tab = n;
                                            self.notice.clear();
                                        }
                                    }
                                });
                        }
                        match &a {
                            Action::Settings => {}
                            Action::Activity => {
                                self.tabs(ui, &["待确认", "接入 Codex", "Herdr 面板"])
                            }
                            Action::New | Action::Edit(_) => {
                                self.tabs(ui, &["基本信息", "阶段清单", "会话与跟进"])
                            }
                            _ => rule(ui),
                        }
                        let editor = matches!(a, Action::New | Action::Edit(_));
                        let preferences = a == Action::Settings && self.tab < 2;
                        let document =
                            matches!(a, Action::Prompt | Action::Report | Action::FinishDay);
                        let footer = editor || preferences || document;
                        let max_content =
                            (ui.available_height() - if footer { 116. } else { 44. }).max(100.);
                        ScrollArea::vertical()
                            .id_salt(("content", self.tab))
                            .max_height(max_content)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width() - 12.);
                                ui.add_space(4.);
                                self.contents(ui, ctx, a.clone());
                                ui.add_space(4.);
                            });
                        if editor {
                            self.task_footer(ui);
                        } else if preferences {
                            self.settings_footer(ui);
                        } else if a == Action::Settings {
                            note(ui, "此页操作即时保存；使用右上角返回工作台。");
                        } else if document {
                            self.document_footer(ui, ctx, &a);
                        }
                        if !self.notice.is_empty() && self.notice != "请先填写阶段目标" {
                            ui.add(
                                Label::new(RichText::new(&self.notice).size(14.).color(INK)).wrap(),
                            );
                        }
                        close
                    },
                )
                .inner
            });
        if self.panel.as_ref() == Some(&a)
            && self.error.is_empty()
            && self.settings_leave.is_none()
            && !(a == Action::Settings && self.playbooks.is_confirming())
            && (page.inner || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)))
        {
            if a == Action::Settings && self.settings_dirty() {
                self.settings_leave = Some(SettingsLeave::Return);
            } else {
                self.notice.clear();
                self.panel =
                    matches!(a, Action::Import | Action::Clear).then_some(Action::Settings);
                if self.panel.is_some() {
                    self.tab = 2;
                }
            }
        }
        if self.settings_leave.is_some() {
            let modal = Modal::new(Id::new("discard-settings")).show(ctx, |ui| {
                ui.heading("放弃未保存的设置？");
                ui.label("更改尚未保存。可以返回继续编辑并保存。");
                ui.horizontal(|ui| {
                    if secondary(ui, "继续编辑") {
                        self.settings_leave = None;
                    }
                    if danger(ui, "放弃更改") {
                        let intent = self.settings_leave.take();
                        self.discard_settings();
                        match intent {
                            Some(SettingsLeave::Return) => {
                                self.panel = None;
                                self.notice.clear();
                            }
                            Some(SettingsLeave::Action(action)) => {
                                self.panel = None;
                                self.act(action);
                            }
                            Some(SettingsLeave::Window) => {
                                self.panel = None;
                                ctx.send_viewport_cmd(ViewportCommand::Close);
                            }
                            None => {}
                        }
                    }
                });
            });
            if modal.should_close() {
                self.settings_leave = None;
            }
        }
    }
    fn contents(&mut self, ui: &mut Ui, ctx: &Context, a: Action) {
        match &a {
            Action::New | Action::Edit(_) => {
                self.edit(ui);
            }
            Action::Plan | Action::Inbox | Action::Study | Action::Project(_) => self.list(ui, &a),
            Action::Settings => self.preferences(ui),
            Action::Discuss => self.discuss_ui(ui, ctx),
            Action::Done => {
                ui.horizontal(|ui| {
                    ui.label(strong("已确认的进展", 18.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary(ui, "生成周报") {
                            self.act(Action::Report);
                        }
                    });
                });
                if self.board.events.is_empty() {
                    note(
                        ui,
                        "还没有已确认的进展。完成工作或验收 AI 汇报后，成果会按日期出现在这里。",
                    );
                }
                let mut previous = None;
                for e in self.board.events.iter().rev() {
                    if previous != Some(&e.date) {
                        ui.add_space(8.);
                        note(ui, &e.date);
                        previous = Some(&e.date);
                    }
                    ui.label(&e.text);
                }
                if self.board.tasks.iter().any(|t| t.done) {
                    rule(ui);
                    section(ui, "已完成的工作");
                }
                for t in self.board.tasks.clone().into_iter().filter(|t| t.done) {
                    if secondary(ui, &format!("重新打开   {}", t.title)) {
                        let mut b = self.board.clone();
                        let item = b.tasks.iter_mut().find(|x| x.id == t.id).unwrap();
                        item.done = false;
                        item.today = true;
                        item.status = "待推进".into();
                        self.commit(b);
                    }
                }
            }
            Action::Submit => self.assistant(ui, ctx),
            Action::Activity => self.activity(ui),
            Action::Finish => {
                section(ui, "这轮完成了什么？");
                note(ui, "确认后会将任务标为完成，并把下方内容写入成果记录。");
                multi(ui, &mut self.buffer, 3);
                let left =
                    active(&self.board).map_or(0, |t| t.steps.iter().filter(|s| !s.done).count());
                if let Some(t) = active(&self.board).filter(|t| !t.later.is_empty()) {
                    ui.checkbox(
                        &mut self.followups,
                        format!("把留到下一轮的 {} 项放进收件箱", t.later.len()),
                    );
                }
                if left > 0 {
                    ui.colored_label(RUST, format!("仍有 {left} 项未勾选。请确认是否提前结束。"));
                }
                ui.horizontal(|ui| {
                    if primary(ui, "确认完成阶段") {
                        if self.buffer.trim().is_empty() {
                            self.notice = "请先填写本轮成果".into();
                            return;
                        }
                        let mut b = self.board.clone();
                        if let Some(t) = b.tasks.iter_mut().find(|t| t.id == b.current) {
                            t.done = true;
                            t.today = false;
                            t.status = "已完成".into();
                            let project = t.project.clone();
                            let future = t.later.clone();
                            if self.followups {
                                for item in future {
                                    let (title, next) = item
                                        .split_once('｜')
                                        .unwrap_or((&item, "确认这一轮的第一步"));
                                    if title.trim().is_empty()
                                        || b.tasks.iter().any(|x| {
                                            !x.done && x.title == title && x.project == project
                                        })
                                    {
                                        continue;
                                    }
                                    let id = b.tasks.iter().map(|x| x.id).max().unwrap_or(0) + 1;
                                    b.tasks.push(Task {
                                        id,
                                        project: project.clone(),
                                        title: title.into(),
                                        next: next.into(),
                                        status: "待安排".into(),
                                        ..Default::default()
                                    });
                                }
                            }
                            b.record(self.buffer.clone());
                            if self.commit(b) {
                                self.focus = false;
                                self.notice = "本轮成果已记录".into();
                            }
                        }
                    }
                    if secondary(ui, "保留进度，回到今日") {
                        self.act(Action::Home)
                    }
                });
            }
            Action::Prompt | Action::Report | Action::FinishDay => {
                if a == Action::Prompt {
                    note(ui, "可直接编辑，复制后粘贴到原会话。Anchor 不会自动发送。");
                } else {
                    note(
                        ui,
                        if a == Action::FinishDay {
                            "确认今天的进展和下次切入点。保存回顾并退出会先生成 Markdown 文件。"
                        } else {
                            "可直接修改下方内容，保存时会生成一份新的 Markdown 文件。"
                        },
                    );
                }
                multiline(ui, &mut self.buffer, 18, "在这里整理内容…");
            }
            Action::Clear => {
                ui.label(
                    "清除当前工作台的任务、上下文文档（含笔记）和成果记录，保留工作偏好和目录设置。不会改动 Obsidian。",
                );
                if danger(ui, "确认清空任务和成果") {
                    if self.commit(Board {
                        memory: self.board.memory.clone(),
                        vault: self.board.vault.clone(),
                        ..Default::default()
                    }) {
                        self.notice = "工作记录已清空".into();
                    }
                }
            }
            Action::Import => {
                ui.label("将用 Markdown 替换任务和成果。现有任务文档会归档到 tasks/archive，导入的任务不继承旧对话和笔记。");
                if primary(ui, "确认从 Obsidian 导入") {
                    match storage::import(&self.board) {
                        Ok(b) => {
                            if self.commit(b) {
                                self.notice = "工作台已导入".into()
                            }
                        }
                        Err(e) => self.error = e,
                    }
                }
            }
            _ => {}
        }
        if matches!(a, Action::Clear | Action::Import) && quiet(ui, "取消，返回工作区") {
            self.panel = Some(Action::Settings);
            self.tab = 2;
        }
    }
    fn document_footer(&mut self, ui: &mut Ui, ctx: &Context, a: &Action) {
        rule(ui);
        ui.horizontal_wrapped(|ui| {
            let copy = if *a == Action::FinishDay {
                secondary(ui, "复制全文")
            } else {
                primary(ui, "复制全文")
            };
            if copy {
                ctx.copy_text(self.buffer.clone());
                self.notice = "已复制到剪贴板".into()
            }
            let save = *a != Action::Prompt && secondary(ui, "保存为 Markdown");
            let quit = *a == Action::FinishDay && primary(ui, "保存回顾并退出");
            if save || quit {
                let path = self.store.root().join(
                    chrono::Local::now()
                        .format("Anchor-%Y%m%d-%H%M%S-%f.md")
                        .to_string(),
                );
                match fs::write(&path, &self.buffer) {
                    Ok(()) if quit => ctx.send_viewport_cmd(ViewportCommand::Close),
                    Ok(()) => self.notice = format!("已保存到 {}", path.display()),
                    Err(e) => self.error = e.to_string(),
                }
            }
        });
    }
    fn list(&mut self, ui: &mut Ui, a: &Action) {
        let project = match a {
            Action::Study => "个人成长",
            Action::Project(p) => p.as_str(),
            _ => "收件箱",
        };
        let today = ready(&self.board).count();
        ui.horizontal_wrapped(|ui| {
            let plan = *a == Action::Plan;
            if plan && primary(ui, "与 AI 调整计划") {
                self.act(Action::Discuss);
            }
            let add = if plan {
                secondary(ui, "＋ 添加任务")
            } else {
                primary(ui, "＋ 添加任务")
            };
            if add {
                self.act(Action::New);
                self.draft.project = project.into();
                self.draft.today = *a == Action::Plan;
            }
            if quiet(ui, "查看今日建议") {
                if self.pending.is_some() {
                    self.notice = "正在等待模型回复，请稍后再试".into();
                    return;
                }
                self.question = "今天怎么安排？".into();
                self.history.clear();
                self.answer = self.config.timeline.plan(&self.board);
                self.panel = Some(Action::Submit)
            }
        });
        note(ui, format!("今日已安排 {today} 项，建议同时推进 3–4 项。"));
        if today > 4 {
            ui.colored_label(RUST, "已经超过 4 项，建议把一项移回收件箱。");
        }
        if *a == Action::Plan {
            rule(ui);
            self.plan_ui(ui);
        }
        let mut found = false;
        for t in self.board.tasks.clone().into_iter().filter(|t| {
            !t.done
                && match a {
                    Action::Plan => true,
                    Action::Inbox => !t.today,
                    _ => t.project == project,
                }
        }) {
            found = true;
            rule(ui);
            ui.label(strong(&t.title, 17.));
            note(ui, format!("{}   ·   {}", t.project, t.status));
            if !t.next.trim().is_empty() {
                ui.label(&t.next);
            }
            ui.horizontal(|ui| {
                if t.id == self.board.current {
                    ui.colored_label(TEAL, "今日重点");
                } else if secondary(ui, "设为重点") {
                    let mut b = self.board.clone();
                    b.current = t.id;
                    b.tasks.iter_mut().find(|x| x.id == t.id).unwrap().today = true;
                    if self.commit(b) {
                        self.panel = Some(a.clone());
                    }
                }
                if secondary(
                    ui,
                    if t.today {
                        "移回收件箱"
                    } else {
                        "加入今日"
                    },
                ) {
                    let mut b = self.board.clone();
                    b.tasks.iter_mut().find(|x| x.id == t.id).unwrap().today = !t.today;
                    if self.commit(b) {
                        self.panel = Some(a.clone());
                    }
                }
                if quiet(ui, "编辑") {
                    self.act(Action::Edit(t.id))
                }
            });
        }
        if !found {
            section(ui, "这里还没有待办");
            note(ui, "点击「添加任务」记录下一步。");
        }
    }
    fn edit(&mut self, ui: &mut Ui) {
        if self.tab == 2 {
            if self.draft.execution.step().is_some() || self.draft.target.is_some() {
                note(ui, "已关联 Codex，请到工作页更改绑定。");
            } else {
                field(ui, "关联会话", &mut self.draft.session);
                self.bind_ui(ui);
            }
            if self.draft.id != 0 {
                rule(ui);
                self.timeline_ui(ui);
            }
        }
        let t = &mut self.draft;

        if self.tab == 0 {
            if t.id != 0 {
                note(ui, format!("任务  #{}", t.id));
            }
            let title = labeled_field(ui, "阶段目标", &mut t.title, "这轮要完成什么？");
            if ui
                .data_mut(|d| d.remove_temp::<bool>(Id::new("focus_task_title")))
                .unwrap_or(false)
            {
                title.request_focus();
            }
            if self.notice == "请先填写阶段目标" {
                if t.title.trim().is_empty() {
                    ui.colored_label(RUST, "请先填写阶段目标");
                } else {
                    self.notice.clear();
                }
            }

            labeled_field(ui, "所属项目", &mut t.project, "留空放入收件箱");
            field(ui, "当前状态", &mut t.status);
            labeled_field(ui, "现在做的原因", &mut t.why, "例如，周五前需要交付结果");
            labeled_field(ui, "下一步", &mut t.next, "写下一个可以立即开始的动作");
        }
        if self.tab == 1 {
            section(ui, "本轮完成条件");
            let mut del = None;
            for (i, s) in t.steps.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut s.done, "").on_hover_text("标记为已完成");
                        ui.add(
                            TextEdit::singleline(&mut s.text)
                                .hint_text(RichText::new("检查项").color(crate::theme::HINT))
                                .margin(Margin::symmetric(10, 8))
                                .desired_width((ui.available_width() - 130.) * 0.41),
                        );
                        ui.add(
                            TextEdit::singleline(&mut s.detail)
                                .hint_text(RichText::new("说明").color(crate::theme::HINT))
                                .margin(Margin::symmetric(10, 8))
                                .desired_width((ui.available_width() - 118.).max(90.)),
                        );
                        if action(ui, "移除", Color32::TRANSPARENT, RUST) {
                            del = Some(i)
                        }
                    });
                });
            }
            if let Some(i) = del {
                t.steps.remove(i);
            }
            if t.steps.is_empty() {
                note(ui, "添加检查项，明确这一轮做到什么程度就可以结束。");
            }
            if secondary(ui, "＋ 检查项") {
                t.steps.push(Step::default())
            }
            rule(ui);
            section(ui, "留到下一轮");
            let mut remove = None;
            for (i, s) in t.later.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(s)
                            .margin(Margin::symmetric(10, 8))
                            .hint_text(
                                RichText::new("下一轮准备做什么？").color(crate::theme::HINT),
                            )
                            .desired_width((ui.available_width() - 118.).max(90.)),
                    );
                    if action(ui, "移除", Color32::TRANSPARENT, RUST) {
                        remove = Some(i)
                    }
                });
            }
            if let Some(i) = remove {
                t.later.remove(i);
            }
            if secondary(ui, "＋ 后续事项") {
                t.later.push(String::new())
            }
        }
    }
    fn task_footer(&mut self, ui: &mut Ui) {
        let t = &mut self.draft;
        rule(ui);
        let mut save = false;
        let mut current = false;
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut t.today, "加入今日计划");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                save = primary(ui, "保存");
                current = secondary(ui, "保存并设为今日重点");
            });
        });
        if !(save || current) {
            return;
        }
        if t.title.trim().is_empty() {
            self.notice = "请先填写阶段目标".into();
            self.tab = 0;
            ui.data_mut(|d| d.insert_temp(Id::new("focus_task_title"), true));
            return;
        }
        t.project = t.project.trim().into();
        t.title = t.title.trim().into();
        if t.project.is_empty() {
            t.project = "收件箱".into()
        }
        if t.next.trim().is_empty() {
            t.next = "确认本阶段的第一步和结束条件".into()
        }
        t.steps.retain(|s| !s.text.trim().is_empty());
        t.later.retain(|s| !s.trim().is_empty());
        let mut b = self.board.clone();
        if t.id == 0 {
            t.id = b.tasks.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        }
        if current {
            b.current = t.id;
            t.today = true;
        }
        if t.project != "个人成长" && t.project != "收件箱" && !b.projects.contains(&t.project)
        {
            b.projects.push(t.project.clone())
        }
        if let Some(x) = b.tasks.iter_mut().find(|x| x.id == t.id) {
            if x.execution.step().is_some() {
                t.execution = x.execution.clone();
                t.target = x.target.clone();
                t.session = x.session.clone();
                t.steps = x.steps.clone();
            }
            *x = t.clone()
        } else {
            b.tasks.push(t.clone())
        }
        if self.commit(b) && self.notice.is_empty() {
            self.notice = "任务已保存".into();
        }
    }
    fn preferences(&mut self, ui: &mut Ui) {
        if self.tab == 0 {
            section(ui, "你的工作习惯");
            ui.collapsing("按任务类型管理偏好", |ui| {
                self.playbooks.ui(ui, self.store.root())
            });
            note(ui, "写下安排工作时希望考虑的优先级、工作节奏和限制。");
            multiline(
                ui,
                &mut self.memory,
                4,
                "例如，上午优先核对重要结果，下午集中回复协作消息。",
            );
            rule(ui);
            ui.horizontal(|ui| {
                ui.label(strong("阶段汇报", 18.));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary(ui, "连接 Codex 与 Herdr") {
                        self.act(Action::Activity);
                        self.tab = 1;
                    }
                });
            });
            labeled_field(
                ui,
                "汇报文件夹",
                &mut self.settings.inbox,
                "留空使用默认目录",
            );
            note(
                ui,
                format!(
                    "默认汇报目录   {}",
                    self.store.root().join("updates").display()
                ),
            );
            rule(ui);
            ui.collapsing("Markdown 同步（可选）", |ui| {
                labeled_field(
                    ui,
                    "Obsidian 目录",
                    &mut self.vault,
                    "可选，填写仓库的完整路径",
                );
                ui.checkbox(
                    &mut self.settings.sync_markdown,
                    "每次确认进度后，同步到 Obsidian 的 Anchor/工作台.md",
                );
            });
        } else if self.tab == 1 {
            self.provider_settings(ui);
        } else {
            if self.tab == 3 {
                self.remote_settings(ui);
            } else {
                self.data_settings(ui);
            }
        }
    }
    fn settings_footer(&mut self, ui: &mut Ui) {
        rule(ui);
        note(ui, "修改后请保存；返回前会确认是否放弃未保存的更改。");
        let save = ui
            .horizontal_wrapped(|ui| {
                let save = primary(ui, "保存设置");
                if self.tab == 0 && quiet(ui, "重新查看入门指导") {
                    self.act(Action::Guide);
                }
                save
            })
            .inner;
        if save {
            let c = self.settings.clone();
            if c.sync_markdown && !std::path::Path::new(self.vault.trim()).is_dir() {
                self.error = "请先选择有效的 Obsidian 目录。".into();
                return;
            }
            if let Err(e) = self.persist_provider(&c) {
                self.error = e;
                return;
            }
            let mut b = self.board.clone();
            b.memory = self.memory.clone();
            b.vault = self.vault.trim().into();
            if self.commit(b) {
                if self.save_config(c) {
                    self.notice = "工作区设置已保存".into();
                    if self.config.sync_markdown {
                        self.publish_markdown();
                    }
                } else {
                    self.panel = Some(Action::Settings);
                }
            }
        }
    }
    fn data_settings(&mut self, ui: &mut Ui) {
        section(ui, "本地与 Obsidian");
        note(ui, format!("本地数据   {}", self.store.root().display()));
        if self.board.vault.is_empty() {
            ui.label("保存 Obsidian 目录后，可手动导入和导出。");
        } else {
            ui.horizontal(|ui| {
                if secondary(ui, "导出到已保存的目录") {
                    match storage::export(&self.board) {
                        Ok(path) => self.notice = path,
                        Err(e) => self.error = e,
                    }
                }
                if secondary(ui, "导入 Markdown…") {
                    self.act(Action::Import)
                }
            });
        }
        rule(ui);
        section(ui, "清空工作记录");
        note(ui, "清空后会保留工作偏好和目录设置。");
        if action(ui, "清空工作记录…", WHITE, RUST) {
            self.act(Action::Clear)
        }
    }
    fn assistant(&mut self, ui: &mut Ui, ctx: &Context) {
        if self.history.is_empty() {
            section(ui, "今天想推进什么？");
        }
        if !self.history.is_empty() {
            ui.horizontal(|ui| {
                ui.label("继续讨论 · 保留本轮对话");
                if self.pending.is_none() && secondary(ui, "新话题") {
                    self.history.clear();
                    self.answer.clear();
                    self.question.clear();
                }
            });
        }
        ui.add_enabled_ui(self.pending.is_none(), |ui| {
            multi(ui, &mut self.question, 3);
            ui.horizontal_wrapped(|ui| {
                let local = self.config.endpoint.is_empty();
                if !local && primary(ui, "向模型提问") {
                    if self.question.trim().is_empty() {
                        self.notice = "请先输入问题".into();
                    } else {
                        self.notice.clear();
                        self.answer.clear();
                        self.ask(ctx);
                    }
                }
                let suggest = if local {
                    primary(ui, "查看今日建议")
                } else {
                    secondary(ui, "查看今日建议")
                };
                if suggest {
                    self.answer = self.config.timeline.plan(&self.board)
                }
                if secondary(ui, "转为任务") {
                    if self.question.trim().is_empty() {
                        self.notice = "请先填写任务内容".into();
                        return;
                    }
                    self.act(Action::New);
                    self.draft.title = self.question.trim().into();
                    if !self.history.is_empty() {
                        self.draft.next = self
                            .answer
                            .lines()
                            .find(|x| !x.is_empty())
                            .unwrap_or_default()
                            .into();
                    }
                }
                if secondary(ui, "确认记为进展") {
                    if self.question.trim().is_empty() {
                        self.notice = "请先填写进展".into();
                        return;
                    }
                    let mut b = self.board.clone();
                    b.record(self.question.clone());
                    if self.commit(b) {
                        self.notice = "已添加到成果记录".into();
                    }
                }
            });
        });
        if self.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                note(ui, "正在等待模型回复…");
            });
        }
        if self.config.endpoint.is_empty() {
            note(ui, "本地建议依据任务状态、最近进展和领导跟进记录生成。");
        }
        if !self.answer.is_empty() {
            rule(ui);
            ui.label(&self.answer);
            if secondary(ui, "复制建议") {
                ctx.copy_text(self.answer.clone());
                self.notice = "已复制建议".into();
            }
        }
        rule(ui);
        self.breakdown_ui(ui, ctx);
    }
    fn activity(&mut self, ui: &mut Ui) {
        if self.tab == 1 {
            self.codex_setup(ui);
            return;
        }
        if self.tab == 2 {
            self.herdr_ui(ui);
            return;
        }
        let dir = self.config.source(self.store.root()).0;
        let running: Vec<_> = self
            .board
            .tasks
            .iter()
            .filter(|t| !t.done && t.execution.step().is_some())
            .map(|t| {
                let origin = t
                    .destination()
                    .map_or_else(String::new, |d| format!("    ·    {}", d.label()));
                (
                    t.id,
                    t.title.clone(),
                    format!("{}{origin}", t.execution.status()),
                )
            })
            .collect();
        for (id, title, status) in running {
            if secondary(ui, &format!("{title}    ·    {status}")) {
                self.act(Action::Expand(id));
                return;
            }
        }
        ui.horizontal(|ui| {
            section(ui, format!("阶段汇报  ·  {}", self.updates.len()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if quiet(ui, "复制目录") {
                    ui.ctx().copy_text(dir.display().to_string());
                    self.notice = "已复制汇报目录".into();
                }
            });
        });
        note(
            ui,
            "本机每 5 秒检查一次，远程约每 15 秒同步。结果由你验收。",
        );
        if self.updates.is_empty() {
            ui.label("现在没有需要你确认的汇报。");
            if quiet(ui, "连接一个 Codex 会话") {
                self.tab = 1;
            }
        }
        for u in self.updates.clone() {
            rule(ui);
            let t = self
                .board
                .tasks
                .iter()
                .find(|t| t.id == u.task_id && !t.done);
            let matched = t.is_some();
            ui.label(strong(
                t.map_or(
                    if u.task_id == 0 {
                        "测试成功 · 不会修改任务"
                    } else {
                        "未匹配到进行中的任务"
                    },
                    |t| &t.title,
                ),
                16.,
            ));
            ui.label(&u.summary);
            ui.label(format!("{}  ·  {}", u.status, u.next));
            ui.horizontal(|ui| {
                let accept = matched && primary(ui, "确认并更新");
                if accept || secondary(ui, "忽略") {
                    if accept {
                        let mut b = self.board.clone();
                        let x = b.tasks.iter_mut().find(|x| x.id == u.task_id).unwrap();
                        x.next = u.next.clone();
                        x.status = u.status.clone();
                        let entry = format!("{} · {}", x.title, u.summary);
                        b.record(entry);
                        if !self.commit(b) {
                            return;
                        }
                    }
                    let mut c = self.config.clone();
                    c.reviewed.push(u.id.clone());
                    if self.save_config(c) {
                        self.updates.retain(|x| x.id != u.id);
                        self.panel = Some(Action::Activity);
                        self.notice = if accept {
                            "已更新任务并记录进展"
                        } else {
                            "已忽略汇报"
                        }
                        .into();
                    }
                }
            });
        }
        rule(ui);
        section(ui, "关联会话");
        if ready(&self.board).next().is_none() {
            note(ui, "先将任务加入今日计划，再关联会话。");
        }
        for t in ready(&self.board) {
            ui.label(format!("#{}   {}", t.id, t.title));
            note(
                ui,
                format!(
                    "{}   ·   {}",
                    t.status,
                    if t.session.trim().is_empty() {
                        "暂未关联"
                    } else {
                        &t.session
                    }
                ),
            );
        }
    }
}
