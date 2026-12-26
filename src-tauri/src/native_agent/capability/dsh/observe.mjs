// Loaded by DSH's --patch only for this process. ACP owns all execution.
// The SDK's read-only Session query fills two ACP gaps: no transcript replay
// and end_turn also covers blocked/error. Never export raw events or thinking.
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { realpath } from 'node:fs/promises'

export const name = 'maris-observer'
export const inject = ['sessionQuery', 'llm']
const request = JSON.parse(readFileSync(new URL('./request.json', import.meta.url), 'utf8'))

// Only project fixed signals from native failure metadata, never response text.
function quota(reason) {
  if (!['error', 'blocked'].includes(reason.kind)) return undefined
  const error = reason.error ?? reason
  const code = error.code ?? error.type
  if (!['insufficient_quota', 'quota_exceeded', 'usage_limit_reached', 'insufficient_balance'].includes(code)
      && !/^(insufficient balance|quota exhausted|quota exceeded|余额不足|额度已耗尽)/i.test(typeof error === 'string' ? error : error.message ?? '')) return undefined
  const reset = error.resetsAt ?? error.reset_at
  const instant = typeof reset === 'string' && /T.*(Z|[+-]\d\d:\d\d)$/.test(reset) ? Date.parse(reset) : reset
  return {code:'quota_exceeded', resetsAt:Number.isSafeInteger(instant) ? instant : undefined}
}

function project({session, events}, detail) {
  const {id, cwd, createdAt, origin} = session
  const hash = createHash('sha256').update(JSON.stringify([id, cwd, createdAt]))
  const row = {id, cwd, createdAt, origin, entries: [], outcome: 'none', complete: true}
  for (const {type, time, data, seq} of events) {
    // Ignore DSH's own seed-close bookkeeping on adoption.
    if (type === 'session/end-seed') continue
    hash.update(JSON.stringify([type, time, seq, data]))
    row.at = time
    if (type === 'turn/start') { row.outcome = 'in_progress'; delete row.quota }
    if (type === 'turn/end') { row.outcome = data.reason.kind; row.quota = quota(data.reason) }
    if (type === 'session/title') row.title = data.title?.slice(0, 120)
    if (type === 'request/header' || type === 'model/selection') {
      const {provider, model, reasoningEffort} = type === 'model/selection' ? data : data.header.config
      row.config = {provider, model, reasoningEffort}
    }
    if (!detail) continue
    const user = type === 'user/message' && data.source?.kind === 'user'
    if (!user && type !== 'assistant/message') continue
    const content = (user ? data : data.message).content
    const text = content.filter(b => b.type === 'text').map(b => b.text).join('\n')
    const tools = content.filter(b => b.type === 'tool-call').map(b => b.name)
    if (text.length > 262144 || tools.length > 400) row.complete = false
    row.entries.push({user, time, text: text.slice(0, 262144), tools: tools.slice(0, 400)})
  }
  row.marker = hash.digest('hex')
  return row
}

async function query(ctx) {
  await ctx.loader.await()
  if (request.catalog) {
    const models = []
    for (const provider of ctx.llm.listProviders()) {
      if (!['deepseek-official', 'deepseek-account'].includes(provider.id)) continue
      const listed = [...await ctx.llm.listModels(provider.id).catch(() => [])]
      // ACP also offers its current selection when a provider has no list.
      if (request.provider === provider.id && request.model && !listed.some(m => m.id === request.model))
        listed.unshift({id: request.model, name: request.model})
      for (const m of listed.slice(0, 64)) {
        try {
          const info = await ctx.llm.resolveModelInfo(provider.id, m.id)
          models.push({provider: provider.id, model: m.id, name: m.name, reasoning: info.reasoning})
        } catch { /* unresolved routes are unavailable */ }
      }
    }
    return {models}
  }
  const folders = new Set(await Promise.all(request.folders.map(path => realpath(path).catch(() => null))))
  folders.delete(null)
  const rows = []
  let skipped = false
  for (const {header, persisted} of await ctx.sessionQuery.listSessions()) {
    if (!persisted || !header.cwd || header.origin === 'subagent' || (request.id && header.id !== request.id)) continue
    if (!folders.has(await realpath(header.cwd).catch(() => null))) continue
    if (rows.length >= 200) { skipped = true; break }
    try {
      const log = await ctx.sessionQuery.readSession(header.id)
      if (log.session.id !== header.id || log.session.cwd !== header.cwd || log.session.origin === 'subagent') throw Error()
      rows.push(project(log, !!request.id))
    } catch { skipped = true }
  }
  return {rows, skipped}
}

export function apply(ctx) {
  if (!request.live) {
    setImmediate(() => query(ctx).then(result => {
      process.stdout.write(JSON.stringify(result), () => process.exit(0))
    }).catch(() => process.exit(1)))
    return
  }
  const report = params => process.stdout.write(JSON.stringify({jsonrpc:'2.0', method:'maris/observed', params}) + '\n')
  ctx.on('agent/created', async ({agent}) => {
    if (agent.session.header.origin === 'subagent') return
    const log = await ctx.sessionQuery.readSession(agent.session.id)
    const {id, cwd, marker} = project(log, false)
    report({id, cwd, marker, pending: agent.inbox.hasPending})
  })
  ctx.on('session/event', (session, event) => {
    if (event.type === 'turn/start') report({id: session.id, start: true})
    if (event.type === 'turn/end') report({id: session.id, end: event.data.reason.kind, quota: quota(event.data.reason)})
  })
}
