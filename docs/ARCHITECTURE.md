# Anchor 0.6 项目架构

[独立架构图](../design/Architecture.svg) · [操作说明](../README.md)

![从 AI 建议到人工确认的三条路径](../design/Architecture.svg)

## 谁负责做决定

**你决定今天做什么，哪些成果可以汇报。** Rust 桌面端持有任务、偏好、原始方案、调整记录和已确认记录。用户主动请求后，审查组件仅返回可逐条采纳的增量建议。DSH 管理模型会话，外部 Codex 和其他代理可以提交阶段汇报。它们都没有直接写入工作台的接口。

例如，首轮数据已采集，并发测试仍未开始。可以把整理结果排到第一位，再将并发测试放回收件箱。调整排序不会改变测试进度。用户验收后，成果才会进入周报。

## 模块与边界

| 模块 | 实现 | 职责 |
| --- | --- | --- |
| 桌面界面 | theme、ui、work、dialogs、discussion | 首页、行内引导、独立工作页、设置与建议预览 |
| 应用协调 | main、desk、services、execution | 分派 Action，校验变更，保存后更新视图 |
| 本地规划 | model、planner | 任务和阶段条件、领导追问、等待依赖、超过四项提示 |
| 首页交付建议 | opportunities、opportunity_scan | 本地筛选、按需请求 DSH、核对候选编号和原始步骤、显式复制交付指令 |
| AI 内核 | dsh、plugins/dsh/planner.yml | 每轮启动隔离的 SDK 会话，经 stdio JSON-RPC 提交提示、等待结果并关闭 |
| 模型协议 | relay、providers、credentials | 单次回环地址和临时令牌，适配 Chat Completions 与 Anthropic Messages，Windows 凭据管理器保管密钥 |
| 外部进展 | integrations、herdr、plugins | Skill、MCP、文件收件箱和只读面板预览 |
| 远程会话 | link、remote_ui、remote.rs、remote.py | 工作绑定、后台 SSH 队列和远端专用目录 |
| 存储 | storage | JSON 快照、上一版备份、并发冲突检查、Markdown 导入导出 |

## 一次 AI 调整如何生效

1. 发送前界面提示涉及工作偏好、未完成任务摘要与最近六轮讨论。点击发送后由后台线程发起请求。连接检查只用合成文本。
2. Rust 启动随安装包分发的 [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) SDK 0.3.0rc2。使用 sdk-minimal 和内嵌配置补丁，禁用文件工具、命令执行、MCP 资源和服务商日志上传。会话使用独立临时目录，关闭时尝试清理。
3. DSH 将消息发给本机一次性回环服务。Rust 核验临时令牌、模型别名、两条消息和工具限制，再把 DSH 的消息转为目标供应商协议。真实密钥仅由 Rust 添加到上游请求。请求禁止重定向。上游文本通过 SSE 交还 DSH，桌面端只接受成功结束的会话结果。失败时显示错误，不绕过 DSH。
4. 返回结构只允许 reply 和 today。Rust 拒绝重复、未知或已完成的编号，工作台变更会使旧建议失效。空列表只用于讨论。只有用户确认才提交今日顺序、范围和重点。
5. 本地计划、任务编辑、周报和专注可离线运行。单项对话写入 Task.context，单项请求结合该任务最近八轮、近期验收、Task.memory、个人笔记、相关早期记录和分类规则。tasks/编号.md 保留手写区并刷新自动区。全局讨论留在内存。删除时会从上一版备份同步移除该项。

## 一次外部执行

用户复制指令后，Execution 持有独立运行编号、步骤序号和待接入的原指令。首页按已有运行恢复待接入行，重新复制不产生新编号。该行不参与模型扫描或新的派工建议。首条有效 started 到达后清除当前记录中的原指令，隐藏待接入行，工作本身继续显示进度。Skill 或 MCP 将 started、progress、blocked、finished 事件写入收件箱。FileSource 按编号排序，desk 按工作、运行编号和连续序号分流。跳号留待重试，迟到的旧运行不会恢复。轮询只保存执行信息，不触发人工完成或写周报。验收时 work 生成已确认记录，要求补充则生成新运行编号。每项工作支持一个在途步骤，多项工作可并行。

## 工作如何对应一个 Codex

- settings.json 只存用户添加的 SSH 别名。OpenSSH 负责账号、端口、密钥和已知主机校验。应用禁用交互、转发与本地命令。SSH 使用固定命令 `python3 -`，通过标准输入传输内置脚本和编码后的请求。用户选择询问后通过 herdr agent prompt 提问，回复在远端按唯一标记提取。每次检查 terminal_id，避免面板重建后误用旧结果。
- list 返回工作区、面板、标题、终端标识、代理和状态。deploy 由用户显式点击，先暂存完整 Skill，再备份和替换旧目录。REMOTE 标记让 Skill 默认写入远端用户自己的 `~/.anchor/reports`。程序不远程删除用户报告。
- 工作的 Target 保存服务器别名、面板号和会话号。手选时先记录服务器和面板，首次有效 started 再补齐会话号。自动识别时允许已配置服务器或本机的首个有效 started 确定来源。用户在不同面板重复粘贴时，仍只有一个来源能推进本轮。
- Execution 的本轮记录包含运行编号、来源、主机名、面板、会话、序号及最后一次进展。只有 SSH 适配器可声明来源别名。环境变量提供的面板号和会话号只用于区分会话，不构成远端账号内的安全隔离。旧版本机未指定面板的回报兼容缺失的 identity。
- 每台服务器在有相关在途执行时约每 15 秒轮询一次。未指定目标时向已添加的机器发送运行编号前缀和已处理序号，锁定后只查询对应服务器。Rust 再校验完整运行编号、任务编号、来源和顺序。每次 SSH 请求限时 15 秒，响应最多 2 MiB，单条报告小于 64 KiB。断线重试和重启恢复使用已持久化的序号。
- 验收或解除本轮关联后，旧回报失效。工作绑定保留至手动解除或删除工作。原始远端文件由用户管理。删除与重启测试使用独立工作区。

## 插件怎么扩展

- 新的报告工具可按 [README](../README.md) 写入独立收件箱。每条 UTF-8 JSON 小于 64 KiB，采用唯一 id 和任务编号，临时文件写完后再重命名。本机默认每 5 秒轮询。远程 Herdr 通过 SSH 同步带运行编号的步骤回报。
- 新的进度来源实现 ActivitySource，再在 Config::source 中接线。现有 FileSource 负责按 id 去重。新的建议来源可实现 Advisor。加入新的模型协议时保留 DSH 会话边界，在 providers 内适配。
- 内部 DSH 插件组合由 planner.yml 编译进程序。外部会话的 [MCP 服务](../plugins/dsh/README.md) 和 [Codex Skill](../plugins/codex/anchor-report/SKILL.md) 独立分发。当前没有运行时加载任意第三方代码的插件商店。
- 本机 Herdr 只读。用户选择本机面板后可主动查看输出，原始终端内容不会自动附在模型请求中。

## 部署与限制

Windows x64 安装包包含 Anchor.exe、runtime 下的 DSH SDK 及许可。独立复制主程序会丢失 AI 能力。开发构建可用 ANCHOR_DSH_PATH 指向 SDK 可执行文件。其他操作系统仍需适配运行时分发、凭据和安装流程。

官方运行时存在[非 C 盘加载问题](https://github.com/deepseek-ai/deepseek-harness/commit/41b0972cf7a12eabb22afc6be32fd49467fdf6eb)。0.4.1 修正了 Windows 加载器对盘符大小写敏感的问题。启动时将子进程工作目录的 c: 或 v: 规范为大写。其他盘符仅为引导进程选择受支持的系统目录。实际 SDK 工作区、用户目录、缓存和临时文件仍指向会话目录，用户系统环境变量保持原样。
