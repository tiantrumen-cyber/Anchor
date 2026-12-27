# 在 DeepSeek Harness 中向 Anchor 汇报

这是可选的本机 MCP stdio 服务，使用 DSH 自带的 [MCP 客户端](https://github.com/deepseek-ai/deepseek-harness/blob/HEAD/packages/mcp/mcp-client/README.md)。仅需 Node.js 22+，无 npm 依赖。Anchor 桌面端无需安装 DSH 或 Node。

## 接入

1. 在 Anchor 设置中指定一个独立的本地「汇报文件夹」，例如 `D:\AnchorInbox`。请勿选择整个工作台数据目录或网络盘。保留默认设置时，使用本机 `%LOCALAPPDATA%\Anchor\updates` 展开后的绝对路径。如果设置了 ANCHOR_DATA_DIR，默认目录为该目录下的 updates。
2. 在 DSH Web 或 Desktop 的 MCP 设置中新建本地 stdio 服务。名称填 `anchor`，命令填 `node`（或 node.exe 的完整路径），参数依次填写脚本、汇报目录两个绝对路径。不要把脚本和目录合并为一个参数。建议仅在需要汇报的范围内启用，并开启调用确认。
3. 使用自定义 DSH 组合时，也可直接加入下面一项。修改两个路径，避免与界面配置重复启用。

```yaml
- id: mcp-anchor
  name: '@deepseek-ai/dsh-mcp-client'
  config:
    serverName: anchor
    transport: stdio
    command: node
    args: ['D:\open_source\anchor\plugins\dsh\anchor.mjs', 'D:\AnchorInbox']
```

4. 连接并检查工具列表，预期出现 `mcp__anchor__propose_progress`。提供真实任务编号后，可向 DSH 说「请用 Anchor 汇报工具为任务 42 提交一次建议，摘要为已核对基线数据，下一步为复测异常项，状态为待验收」。在 Anchor 中核对并手动确认。连接探测和工具发现不产生汇报。停用时移除该 MCP 配置，已提交文件仍会保留。

## 数据边界

步骤执行时，把 Anchor 独立工作页生成的指令贴给外部会话。每次工具调用保留原 task_id 和 run_id，并提交 seq、phase、summary 和 next。seq 从 1 连续增加，首条必须是 started，之后可用 progress、blocked，最终用 finished。交付时附证据和产物位置，等待用户验收。未收到开始回报前不会显示执行中。

普通汇报使用正整数 `task_id`、非空字符串 `summary`、`next` 和可选的 `status`（默认「待验收」）。每次成功调用都会在指定目录生成一份小于 64 KiB 的 UTF-8 JSON，先写临时文件再改名。重试会生成新的建议。返回的编号仅代表写入成功，无法验证任务是否存在或已经验收。

脚本不联网、不读取工作台、会话或凭据，也不向会话发送指令。DSH 自身的模型和日志可能接触工具参数和结果，请勿提交密钥或原始敏感日志。此配置面向本机运行的 DSH，路径由 DSH 主机解析。

## 本地测试

在 Anchor 仓库根目录执行 `node --test plugins/dsh/anchor.test.mjs`。测试用临时目录和真实子进程验证 MCP 2025-11-25 初始化、工具发现、提交与错误处理，无需模型或 DSH。DSH 仍在开发预览期，升级后请按上面的连接步骤复核客户端兼容性。
