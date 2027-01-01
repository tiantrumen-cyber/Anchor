# Anchor 0.9.3

界面使用 Cerulean Air 的天青画布、浮动卡片与胶囊导航；工作和设置仍由本机 Rust 原生界面处理。显示字体使用 Outfit、DM Sans 和 DM Mono，中文保留 Anchor Sans SC；字体许可随安装程序提供。

远程询问会区分面板忙碌、终端更换、发送失败与读取异常。临时读取故障会自动重试，连续三次失败后提示原因。手动点击「询问当前进展」会新增一轮问答。

## 从已有工作继续规划

- 首页点击「快速记录」直接保存目标；按 Enter 或点击「添加工作」进入手动编辑页。默认提供五行步骤，空行不会保存；拖动手柄或在输入行按 Alt 加上下方向键可调整顺序。
- 首页建议按内容换行，页面整体可滚动；AI 交接建议可按需展开。
- 离开新建页或设置页时，未保存的内容会先提示确认；设置标签间切换会保留编辑内容。关闭窗口同样适用。
- 可选类型偏好和远程 Codex 面板。面板优先显示 Herdr 标签，辅以服务器和面板编号；旧版 Herdr 无标签时回退到终端标题或编号。主动询问时仅请求现状摘要；停止等待不会撤回已发出的提问。用户也可主动请求整份计划审查或单步细化，逐条修改、采纳或忽略建议。
- 「设置 → 工作偏好 → 按任务类型管理偏好」可编辑通用规则和分类 Markdown，保存在工作区 preferences 目录。自动分类按内置关键词匹配，支持手动切换和新建类型。
- 每项工作对应 tasks/任务编号.md。展开工作页的「任务上下文 · 笔记与历史」可查看记录、编辑个人笔记。外部编辑请写在顶部自动区标记之前。模型可在讨论后更新记忆。个人笔记前 4000 字、任务记忆、相关旧记录、最近八轮和近期验收结论随本项讨论发送。删除或清空会删除任务文档，导入时旧文档归档到 tasks/archive。

Windows x64 工作台，Rust + egui。安装包包含 DSH 会话内核。全新工作区为空，升级保留已有数据。设计依据见 [产品基线](docs/PRODUCT.md) 和 [架构](docs/ARCHITECTURE.md)。

0.6.2 在会话列表中显示 Herdr 面板标题，缺少标题时显示面板编号。重名面板会附带编号以便区分。

0.6.1 让已复制的步骤一直留在首页，收到有效接手回报后再移出建议区。工作列表移除了上下移动按钮。更新时先退出正在运行的 Anchor，安装到原目录即可保留工作区。

![Anchor 首页 · 演示数据](docs/screens/today.png)

[交付要求](docs/screens/offer.png) · [独立工作页](docs/screens/work.png) · [模型选择](docs/screens/providers.png) · [远程连接设置](docs/screens/remote.png) · [界面核对清单](docs/DESIGN.md) · [MIT 许可证](LICENSE) · [字体许可](assets/fonts/README.md)

## 第一次使用

1. 在工作台输入目标，按 Enter 编辑计划，或点击「快速记录」直接保存。配置模型是可选的，可在「设置 → 模型服务」选择供应商并保存密钥。
2. 手动编排步骤后可直接保存，或主动请求 AI 审查。模型只提供增量建议，用户逐条决定是否采用。首次引导在真实页面内，可跳过，也可从工作偏好重新开启。
3. 首页按优先级从上到下排列所有未完成工作。直接拖动工作行，或选中后用 Alt + 上下方向键排序。「调整安排」可根据今天的变化生成建议，确认后才采用。首页摘要依照本地排序、步骤、执行和跟进信息生成，不会自动调用模型。
4. 点击一行打开步骤侧栏，按「展开」进入独立工作页。左侧可讨论如何拆解、哪些结论可以先汇报。右侧展示步骤、当前进度、汇报节点和总结，AI 提议的修改需手动采用。每项工作独立保存对话，在任务上下文中可回看历史。全局调整使用工作偏好、未完成工作摘要和最近六轮全局讨论。
5. 「已完成」可查看确认记录、生成周报和重新打开工作。「收工」可生成当天回顾。工作页通过「更多 → 删除工作」进入确认，删除会清除本地该项对话、步骤、执行关联和备份中的该项。已确认成果、原始回报文件、外部会话及导出文件保留。外部 AI 不会随删除自动停止。

## 首页先交给 AI

例如，第一步是人工确认环境，第二步是调研接口验证方法。只要调研能独立推进，首页就能列出第二步。按工作优先级每项推荐一步，每组最多三项。点击建议行查看需要的材料、交付物和停止条件。可收起、换一组，或进入对应工作。

- 首页默认在本地检查未完成的步骤。你在工作页明确标记的分工优先，等待依赖、执行中和待你验收的工作会跳过。建议不会自动调整工作顺序。
- 「复制指令」针对对应步骤生成指令。如果原话尚未拆分，「添加并复制」会先保存建议的步骤。把指令粘贴给选定的 Codex 会话。
- [已复制，待接入](docs/screens/pending.png) 的步骤在重启后仍保留。「重新复制」沿用同一条指令和执行编号。收到有效的 started 回报后，该行才从建议区移除，并在工作列表显示「执行中」。最终结果仍由你验收。升级前已复制的步骤也会保留，但旧版没有保存原指令，只能查看工作。
- 配置模型后，可主动点「让 AI 再分析」。DSH 会发送候选工作与步骤的编号、标题、原因、下一步、状态、汇报节点及符合条件的步骤文字。请求不含私人对话、会话绑定或终端输出。分析失败会保留本地建议。

## 连接远程 Herdr 中的 Codex

1. 在 Windows 终端确认 `ssh gpu-lab` 能免交互登录，且你已经核对过主机密钥。将示例别名替换为自己 SSH 配置里的名称。远端需在非交互 SSH 环境中能运行 `python3`（3.7+）和 `herdr pane list`。使用同一远端账号运行 Herdr、Codex 和 Skill。
2. 在「设置 → 远程连接」填别名，点「添加并检查连接」。对每台服务器点一次「部署或更新 Skill」。这一步会写入远端 `~/.codex/skills/anchor-report` 和 `~/.anchor/reports`，旧版移入 `~/.codex/anchor-backups`。在远端 Herdr 里新开 Codex 会话。
3. 打开工作页，在右侧「Codex 会话」下刷新并选中目标面板。一个主会话带多个子会话时，选择主会话。也可保持「自动识别」，第一个通过校验的接手回报会确定绑定。每条指令只粘贴给一个会话。
4. 点击「复制步骤指令」，粘贴给对应的 Codex。执行指令仍需手动粘贴。收到 started 后，工作页显示服务器、面板号和会话号末八位。之后只接受相同来源、同一会话的连续回报。每项工作同时跟进一个步骤，多项工作可并行。
5. 远端约每 15 秒同步一次，可展开「Codex 会话」立即同步。收到交付后核对证据，选择「确认验收」「要求补充」或「不采纳」。验收后才勾选步骤并记录成果，下一步默认沿用原会话。更换会话时先处理在途步骤，再解除会话绑定并重新选择。解除本轮关联不会终止外部进程。
6. 一直显示「待接入」时，检查是否在目标面板使用了更新后的 Skill、是否发出 started、远端是否设置了其他 ANCHOR_INBOX。脚本需要 HERDR_PANE_ID 和 CODEX_THREAD_ID 或 CODEX_SESSION_ID。序号有缺口时从漏掉的序号补发。执行中 24 小时没有进展会显示状态未知。断网后自动重试，重启会继续读取未处理回报。

SSH 只访问已添加的别名。检查连接读取面板元数据，轮询读取匹配本轮的汇报文件。移除连接会保留远端文件。面板号和会话号由回报工具从进程环境读取，可防误贴或错绑，无法防止持有远端账号的人伪造回报。只添加可信服务器。

## 在本机使用 Codex

在「AI 动态 → 接入 Codex」安装内置 [Skill](plugins/codex/anchor-report/SKILL.md)，或复制 [MCP 配置](plugins/dsh/README.md) 到外部客户端。旧版 Skill 可备份并更新。MCP 需 Node.js 22+，桌面端内置 DSH 无需另装 Node。本机每 5 秒检查汇报目录。旧版普通汇报仍在「AI 动态」中处理。仅本机明确点击查看时读取已绑定面板最近的输出。

接入页显示实际的 Codex Skill 安装目录；只有 updates 目录并不表示 Skill 或 MCP 已安装或已加载。安装后新开 Codex 会话加载 Skill；已运行会话不会自动刷新，可按步骤指令给出的本机脚本绝对路径阅读 Skill 并用 Python 3 直接调用。远端必须在目标服务器部署，使用远端路径和身份。脚本写入失败或客户端未配置 MCP 时请检查错误和目标目录，不要补造 started/finished 或会话身份。

若会话已经完成但没有有效汇报，在关联步骤的工作页选择「手工录入交付与证据」，由用户填写并录入待验收。内容明确标为用户手工转录，不会自动勾选步骤；请核对原始证据后再点「确认验收」。迟到的真实回报仍按原协议接收并保留，不覆盖手工内容；不采纳手工内容可恢复真实执行状态。不要粘贴密钥或原始日志。

## 数据与边界

默认保存在 %LOCALAPPDATA%\Anchor，可用 ANCHOR_DATA_DIR 更改。board.json 与 board.previous.json 是本地明文工作快照，需保护目录。待接入的原指令保存在本地工作快照，接手或解除关联后从当前记录移除。上一份备份可能仍含该指令。settings.json 保存设置和时间线。卸载不会删除数据和凭据。旧 Markdown 交换功能保留，不包含私人聊天和运行关联。导入会替换工作台。此版本不检索或维护 Obsidian 长期记忆。

## 构建与验证

在项目根目录用 Windows MSVC Rust 工具链与 Windows SDK。按下文设定隔离测试目录。首次构建请先运行 `cargo fetch --locked` 下载依赖。打包脚本支持 -Compiler 指定现有 NSIS。

```powershell
New-Item -ItemType Directory -Force "$pwd\target" | Out-Null
$env:TEMP = "$pwd\target"
$env:TMP = $env:TEMP
$env:ANCHOR_DATA_DIR = "$pwd\target\qa-$([guid]::NewGuid())"
$env:CODEX_HOME = $env:ANCHOR_DATA_DIR
$env:ANCHOR_INBOX = "$env:ANCHOR_DATA_DIR\updates"
powershell -NoProfile -ExecutionPolicy Bypass -File packaging/runtime.ps1
$env:ANCHOR_DSH_PATH = "$pwd\dist\runtime\deepseek-harness-sdk-runtime-win-x64.exe"
cargo fmt --check
cargo test --release --offline --locked
cargo test --release --offline --locked dialogs::tests::workflows -- --ignored
node --test plugins/dsh/anchor.test.mjs
python -B plugins/codex/test_report.py
# SSH 回环测试需 Windows OpenSSH 和临时测试服务器依赖
npm.cmd install --prefix target/ssh-qa-deps --cache target/npm-cache --ignore-scripts --omit=optional --no-audit --no-fund --no-save --no-package-lock ssh2@1.17.0
node packaging/test-remote.cjs --cargo
cargo build --release --offline --locked --features qa
powershell -NoProfile -ExecutionPolicy Bypass -File packaging/smoke.ps1 -ExerciseFocus -Replay
cargo build --release --offline --locked
powershell -NoProfile -ExecutionPolicy Bypass -File packaging/windows.ps1
```

QA 回放仅编译在 qa 特性里。正式包必须重新执行无特性的构建。安装包带 /S /PORTABLE /D=绝对路径 可仅解包；/D 必须是最后一个参数。
