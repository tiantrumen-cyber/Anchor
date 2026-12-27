---
name: anchor-report
description: 当用户要求向 Anchor 汇报当前会话的任务进展、阻塞或待验收成果时使用。按用户粘贴的任务编号写入阶段提案，供用户在 Anchor 中审核。
---

# Anchor 阶段汇报

用户可在当前会话粘贴「绑定 Anchor 任务 42，有明确进展、遇到阻塞或等待验收时汇报」或「向 Anchor 任务 42 汇报本次成果」。

- 只用本会话中用户明确指定的任务编号。缺失或有歧义时先询问。仅绑定时不发提案，不持久化绑定，不读取其他会话、终端历史或 Anchor 工作台。
- 按用户指定的时机汇报。只写当前会话已核实的事实和具体下一步，同一阶段不重复提交。省略密钥、原始日志和无关信息。
- 未提供执行标识时，每次只选下列一条命令，替换示例编号和内容。脚本路径相对本 SKILL.md，执行时使用实际绝对路径。使用 Python 3.7+，按环境选择 python、python3 或 py -3。

```sh
# 明确进展
python scripts/report.py --task 42 --summary "已核对 12 项基线数据，发现 2 项偏差" --next "复测这 2 项" --status "进行中"
# 阻塞
python scripts/report.py --task 42 --summary "缺少测试板访问权限，复测暂停" --next "请管理员开通只读权限后继续复测" --status "阻塞"
# 等待验收
python scripts/report.py --task 42 --summary "两项复测均通过，结果已写入复测表" --next "请负责人核对复测表并验收" --status "待验收"
```

普通安装的收件箱依次取 `--inbox "目录"`、环境变量 `ANCHOR_INBOX`、Windows 默认目录 `%LOCALAPPDATA%\Anchor\updates`。其他平台需指定前两者之一。跨机器时使用已挂载或同步的专用汇报目录。

成功后告知用户任务编号、状态和提案 ID。失败时说明原因。仅提交提案，禁止自动修改进度、勾选任务或代替用户验收。


## 用户提供了步骤执行标识时

用户粘贴的步骤指令带有 `run_id=ax1-...`，只在该步骤中使用它和同一条指令的工作编号。请使用下列参数替代上面的普通提案。把 RUN_ID 替换为完整标识。缺少字段或脚本版本不支持时先告知用户，不要降级为普通提案。

```sh
python scripts/report.py --task 42 --run-id RUN_ID --seq 1 --phase started --summary "已接手汇总步骤" --next "核对数据范围"
python scripts/report.py --task 42 --run-id RUN_ID --seq 2 --phase progress --summary "已整合两份数据" --next "标记需复测的版本"
python scripts/report.py --task 42 --run-id RUN_ID --seq 3 --phase blocked --summary "缺版本号" --next "请提供测试版本"
python scripts/report.py --task 42 --run-id RUN_ID --seq 4 --phase finished --summary "已生成结果表，证据见表内来源列，未覆盖新版" --next "请核对复测范围"
```

远端部署在本技能根目录有 `REMOTE` 标记时，默认写到当前用户的 `~/.anchor/reports`。无需传 `--inbox`，也不要使用其他机器的本地路径。显式参数或 `ANCHOR_INBOX` 仍优先。

步骤回报由脚本自动附带本机主机名、当前 Herdr 面板编号和 Codex 会话编号。首次开始后请始终在同一面板、同一会话中回报。不要手工填写、覆写或猜测身份，不要输出环境变量。缺少身份时告知用户，回到正确会话后重试。

这些是示例，逐条按实际情况选择。真正接手时先发送 started。每次写入成功后序号加一，不能跳号。进展和阻塞可省略或多次出现，阻塞解除后继续用下一序号。相同回报重试沿用原序号。最终提交 finished 时说明产物位置、证据、局限和待确认项，结束本次执行。不要同时使用 MCP 重复发送。脚本成功仅表示已写入文件。