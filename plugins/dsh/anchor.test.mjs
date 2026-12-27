import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { hostname, tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import test from 'node:test'

const script = fileURLToPath(new URL('./anchor.mjs', import.meta.url))
const args = { task_id: 42, summary: '阶段完成', next: '验证数据' }
function run(inbox, calls, identity = {}) {
  const messages = [
    { id: 0, method: 'initialize', params: { protocolVersion: '2025-11-25', capabilities: {}, clientInfo: { name: 'test', version: '1' } } },
    { method: 'notifications/initialized' },
    { id: 1, method: 'tools/list' },
    ...calls.map((a, i) => ({ id: i + 2, method: 'tools/call', params: { name: 'propose_progress', arguments: a } })),
  ]
  const input = messages.map(m => JSON.stringify({ jsonrpc: '2.0', ...m })).join('\n') + '\n'
  const env = { SystemRoot: process.env.SystemRoot, TMP: tmpdir(), TEMP: tmpdir(), TMPDIR: tmpdir(),
    HERDR_PANE_ID: 'pane-1', CODEX_THREAD_ID: 'thread-1', CODEX_SESSION_ID: 'fallback', ...identity }
  const p = spawnSync(process.execPath, [script, inbox], { env, input, encoding: 'utf8' })
  assert.equal(p.status, 0, p.stderr)
  const replies = p.stdout.trim().split('\n').map(line => JSON.parse(line))
  assert.equal(replies.length, calls.length + 2)
  assert.equal(replies[0].result.protocolVersion, '2025-11-25')
  assert.deepEqual(replies[1].result.tools.map(t => t.name), ['propose_progress'])
  return replies.slice(2).map(r => r.result)
}

function temp(t) {
  const dir = mkdtempSync(join(tmpdir(), 'anchor dsh-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  return dir
}

test('probe and invalid calls leave no files', t => {
  const dir = temp(t)
  run(dir, [])
  const invalid = [{ task_id: 0 }, { task_id: 1.5 }, { summary: ' ' }, { next: null },
    { status: '' }, { inbox: '..' }, { summary: '中'.repeat(22000) }]
  for (const r of run(dir, invalid.map(x => ({ ...args, ...x })))) assert.equal(r.isError, true)
  assert.deepEqual(readdirSync(dir), [])
})

test('two proposals are unique, complete and match Anchor Update', t => {
  const dir = join(temp(t), '汇报')
  const replies = run(dir, [args, { ...args, status: '等待确认' }])
  const names = readdirSync(dir)
  assert.equal(names.length, 2)
  for (const name of names) {
    const record = JSON.parse(readFileSync(join(dir, name), 'utf8'))
    assert.equal(name, record.id + '.json')
    const index = replies.findIndex(r => !r.isError && r.content[0].text.includes(record.id))
    assert.ok(index >= 0)
    assert.deepEqual(record, { id: record.id, ...args, status: index ? '等待确认' : '待验收' })
  }
})

test('write errors return no local path and leave existing file intact', t => {
  const path = join(temp(t), 'occupied')
  writeFileSync(path, 'original')
  const [r] = run(path, [args])
  assert.equal(r.isError, true)
  assert.ok(!r.content[0].text.includes(path))
  assert.equal(readFileSync(path, 'utf8'), 'original')
})


test('bound reports sort by sequence and reject partial or invalid bindings', t => {
  const dir = temp(t)
  const run_id = 'ax1-' + 'b'.repeat(32)
  const first = { ...args, run_id, seq: 1, phase: 'started' }
  const bad = [{ run_id: '../x' }, { seq: 2 }, { phase: 'finished' }, { seq: 0 },
    { phase: 'unknown' }, { run_id: null }, { seq: undefined }]
  const phases = ['started', 'progress', 'blocked', 'finished']
  const replies = run(dir, [...bad.map(x => ({ ...first, ...x })),
    ...phases.map((phase, i) => ({ ...first, seq: i + 1, phase }))])
  assert.ok(replies.slice(0, bad.length).every(r => r.isError))
  assert.ok(replies.slice(bad.length).every(r => !r.isError))
  const names = readdirSync(dir).sort()
  assert.equal(names.length, 4)
  for (const [i, file] of names.entries()) {
    const row = JSON.parse(readFileSync(join(dir, file), 'utf8'))
    assert.deepEqual(row.identity, { pane: 'pane-1', thread: 'thread-1', host: hostname() })
    assert.ok(row.id.startsWith([run_id, String(i + 1).padStart(10, '0'), phases[i], ''].join('.')))
    assert.match(row.id.split('.').at(-1), /^[0-9a-f]{32}$/)
    assert.equal(row.status, ['执行中', '执行中', '已阻塞', '待我确认'][i])
  }
})
test('bound MCP reports reject spoofed identity and use the session fallback', t => {
  const dir = temp(t)
  const first = { ...args, run_id: 'ax1-' + 'c'.repeat(32), seq: 1, phase: 'started' }
  const replies = run(dir, [{ ...first, identity: { pane: 'other' } }, first],
    { CODEX_THREAD_ID: ' ', UNRELATED: 'not-for-report' })
  assert.deepEqual(replies.map(r => r.isError), [true, false])
  const names = readdirSync(dir)
  assert.equal(names.length, 1)
  const data = readFileSync(join(dir, names[0]), 'utf8')
  assert.ok(!data.includes('not-for-report'))
  assert.deepEqual(JSON.parse(data).identity, { pane: 'pane-1', thread: 'fallback', host: hostname() })
})
