# Anchor 工作约定

- UI system: cerulean-air

本仓库后续任务默认沿用以下分工，无需用户重复说明。

## 面板分工

- 主面板（master）担任设计者和监督者。负责理解需求、设计方案和接口、拆分任务、制定验收标准、跟踪进度、审核变更、独立验证、打包和 GitHub 提交。主面板可维护本约定和派工说明。
- 具体开发工作交给其他 Herdr Codex 面板，包括代码、测试、缺陷修复和随版本更新的文档。主面板发现问题后给出复现方法和验收要求，交回开发面板修复，再复核。
- 优先复用 Anchor 工作区内现有的 slave 面板，按需串行派工。按工作区、标签名、项目目录和代理状态核对目标，不依赖固定面板编号。不要随意创建面板或占用其他项目的会话。没有可用开发面板时先说明情况。
- 开发面板收到主面板明确派工后直接在指定范围内实现并汇报，避免再次转派。各面板共用工作目录，保留已有工作，不擅自覆盖、回退、提交或推送他人的修改。

## 交付

- 主面板检查实际差异，按变更范围做独立验证，说明已测内容和尚未验证的边界。桌面版本更新按 README 使用隔离目录、正式构建和安装包验证。
- 更新通过审核和验证后，由主面板提交本次相关变更并推送到 GitHub，核对远端提交。默认使用当前跟踪分支，不强推。交付时提供提交链接和适用的安装包路径。用户明确要求只讨论、暂不提交或指定其他交付方式时按当次要求执行。
- 不提交密钥、私人任务数据、终端内容、临时派工文件和构建产物。

## Ruflo Integration

When working on multi-file tasks or complex features, use ToolSearch to find and invoke ruflo MCP tools.
Key tools: memory_store, memory_search, hooks_route, swarm_init, agent_spawn.
Check system-reminder tags for [INTELLIGENCE] pattern suggestions before starting work.
