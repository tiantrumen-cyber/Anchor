// Local MCP stdio server. No startup writes during DSH discovery or probes.
import { randomUUID } from 'node:crypto'
import { mkdir, open, rename, unlink } from 'node:fs/promises'
import { hostname } from 'node:os'
import { isAbsolute, join } from 'node:path'
import { createInterface } from 'node:readline'

const inbox = process.argv[2]
if (!inbox || !isAbsolute(inbox) || /^[/\\]{2}/.test(inbox) ||
    (process.platform === 'win32' && !/^[a-z]:[/\\]/i.test(inbox))) {
  console.error('Usage: node anchor.mjs <absolute local Anchor inbox>')
  process.exit(1)
}

const phases = { started: '执行中', progress: '执行中', blocked: '已阻塞', finished: '待我确认' }
const tool = {
  name: 'propose_progress',
  description: '仅在用户要求汇报时，向 Anchor 写入一条待人工确认的阶段进展。使用用户提供的任务编号，不含密钥或原始日志。不会更改任务或确认完成。',
  inputSchema: {
    type: 'object', additionalProperties: false,
    required: ['task_id', 'summary', 'next'],
    properties: {
      task_id: { type: 'integer', minimum: 1, maximum: Number.MAX_SAFE_INTEGER },
      summary: { type: 'string', description: '可核实的阶段成果' },
      next: { type: 'string', description: '下一步或验收动作' },
      run_id: { type: 'string', pattern: '^ax1-[0-9a-f]{32}$', description: '使用用户复制的执行标识，与 seq、phase 一起提供' },
      seq: { type: 'integer', minimum: 1, maximum: 4294967295, description: '首次 started 用 1，每次写入成功后加 1' },
      phase: { type: 'string', enum: Object.keys(phases) },
      status: { type: 'string', description: '建议状态，默认待验收' },
    },
  },
}

function result(text, isError = false) {
  return { content: [{ type: 'text', text }], isError }
}

async function propose(args) {
  const { task_id, summary, next, status = '待验收' } = args ?? {}
  if (!Number.isSafeInteger(task_id) || task_id < 1 ||
      Object.keys(args).some(k => !Object.hasOwn(tool.inputSchema.properties, k)) ||
      ![summary, next, status].every(v => typeof v === 'string' && v.trim() && v.isWellFormed())) {
    return result('请提供正整数 task_id、非空 summary、next 和可选的非空 status。', true)
  }
  const stamp = new Date().toISOString().slice(0, 19).replace(/[-:]/g, '')
  const { run_id, seq, phase } = args
  const tracked = [run_id, seq, phase].some(x => x !== undefined)
  if (tracked && (typeof run_id !== 'string' || !/^ax1-[a-f0-9]{32}$/.test(run_id) ||
      !Number.isInteger(seq) || seq < 1 || seq > 4294967295 ||
      typeof phase !== 'string' || !Object.hasOwn(phases, phase) || (seq === 1) !== (phase === 'started'))) {
    return result('请同时提供 run_id、seq、phase，首次使用 seq=1 和 phase=started。', true)
  }
  const id = tracked
    ? [run_id, String(seq).padStart(10, '0'), phase, randomUUID().replaceAll('-', '')].join('.')
    : stamp + '-dsh-' + randomUUID()
  // Binding fields are process facts, never model-controlled arguments.
  const identity = tracked ? {
    pane: process.env.HERDR_PANE_ID?.trim() || '',
    thread: process.env.CODEX_THREAD_ID?.trim() || process.env.CODEX_SESSION_ID?.trim() || '',
    host: hostname(),
  } : undefined
  const data = JSON.stringify({ id, task_id, identity, summary: summary.trim(), next: next.trim(), status: tracked ? phases[phase] : status.trim() })
  if (Buffer.byteLength(data) >= 65536) return result('请将汇报缩短至 64 KiB 以下。', true)

  const tmp = join(inbox, id + '.tmp')
  try {
    await mkdir(inbox, { recursive: true })
    const file = await open(tmp, 'wx', 0o600)
    try {
      try { await file.writeFile(data) } finally { await file.close() }
      await rename(tmp, join(inbox, id + '.json'))
    } catch (error) {
      await unlink(tmp).catch(() => {})
      throw error
    }
  } catch {
    return result('写入失败，请检查本地汇报目录与权限。', true)
  }
  if (tracked) return result('已写入步骤回报 ' + id + '，请以 Anchor 中的接收状态为准。')
  return result('已提交建议 ' + id + '，待用户在 Anchor 中确认。')
}

// Negotiate a legacy MCP revision supported by DSH's stdio client.
let initialized = false
async function handle(line) {
  let message
  try { message = JSON.parse(line) } catch {
    return { id: null, error: { code: -32700, message: 'Parse error' } }
  }
  const { id, method, params } = message ?? {}
  if (message?.jsonrpc !== '2.0' || typeof method !== 'string') {
    return { id: null, error: { code: -32600, message: 'Invalid request' } }
  }
  if (id === undefined) return
  if (method === 'ping') return { id, result: {} }
  if (method === 'initialize') {
    initialized = true
    return { id, result: {
      protocolVersion: '2025-11-25', capabilities: { tools: {} },
      serverInfo: { name: 'anchor', version: '0.1.0' },
    } }
  }
  if (!initialized) return { id, error: { code: -32002, message: 'Not initialized' } }
  if (method === 'tools/list') return { id, result: { tools: [tool] } }
  if (method === 'tools/call') {
    if (params?.name !== tool.name) return { id, error: { code: -32602, message: 'Unknown tool' } }
    return { id, result: await propose(params.arguments) }
  }
  return { id, error: { code: -32601, message: 'Method not found' } }
}

for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
  const response = await handle(line)
  if (response) console.log(JSON.stringify({ jsonrpc: '2.0', ...response }))
}
