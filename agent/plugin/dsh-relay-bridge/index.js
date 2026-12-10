//! dsh-relay-bridge Host plugin.
//!
//! Exposes a local newline-delimited JSON-RPC 2.0 endpoint over a Windows named
//! pipe. The only mutation path is Agent.followup(); the bridge never appends
//! Session events or talks to persistence directly.

import { createServer } from 'node:net'
import { createHash, randomBytes, randomUUID, timingSafeEqual } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, unlinkSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'

const PROTOCOL = 1
const BRIDGE_VERSION = '1.0.2'
const MAX_BODY_BYTES = 4 * 1024 * 1024
const MAX_TEXT_CHARS = 4 * 1024 * 1024
const DEFAULT_TIMEOUT_MS = 300_000
const DEFAULT_SUMMARY_CHARS = 2_000
const TERMINAL = new Set(['completed', 'error', 'aborted', 'timeout', 'unknown'])

function dshHome() {
  return process.env.DSH_HOME || join(homedir(), '.dsh')
}

function relayRoot() {
  return process.env.DSH_RELAY_HOME || join(dshHome(), 'relay')
}

function discoveryDir() {
  return process.env.DSH_RELAY_DISCOVERY_DIR || join(dshHome(), 'run', 'dsh-relay')
}

function logDir() {
  return process.env.DSH_RELAY_LOG_DIR || join(relayRoot(), 'logs')
}

function dshVersion() {
  if (process.env.DSH_VERSION) return process.env.DSH_VERSION
  const dir = process.env.DSH_INSTALL_DIR
  if (!dir) return null
  try {
    const manifest = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'))
    return typeof manifest.version === 'string' ? manifest.version : null
  } catch {
    return null
  }
}

function defaultTokenPath() {
  return process.env.DSH_RELAY_TOKEN_FILE || join(relayRoot(), 'token')
}

function ensureDir(path) {
  mkdirSync(path, { recursive: true })
}

function readToken() {
  if (process.env.DSH_RELAY_TOKEN) return { token: process.env.DSH_RELAY_TOKEN, source: 'env' }
  const path = defaultTokenPath()
  if (existsSync(path)) {
    const token = readFileSync(path, 'utf8').trim()
    if (token.length >= 32) return { token, source: 'file', path }
  }
  const token = randomBytes(32).toString('hex')
  ensureDir(relayRoot())
  writeFileSync(path, `${token}\n`, { mode: 0o600 })
  return { token, source: 'file', path }
}

function tokenMatches(expected, actual) {
  if (typeof actual !== 'string' || actual.length === 0) return false
  const a = Buffer.from(expected)
  const b = Buffer.from(actual)
  return a.length === b.length && timingSafeEqual(a, b)
}

function isoNow() {
  return new Date().toISOString()
}

function processAlive(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false
  try {
    process.kill(pid, 0)
    return true
  } catch (error) {
    return error?.code === 'EPERM'
  }
}

function cleanupStaleDiscovery() {
  let names = []
  try { names = readdirSync(discoveryDir()) } catch { return }
  for (const name of names) {
    if (!name.endsWith('.json')) continue
    const path = join(discoveryDir(), name)
    try {
      const descriptor = JSON.parse(readFileSync(path, 'utf8'))
      if (descriptor?.transport === 'pipe' && processAlive(Number(descriptor.pid))) continue
      unlinkSync(path)
      console.error(`dsh-relay-bridge: removed stale discovery ${name}`)
    } catch {
      try { unlinkSync(path) } catch { /* ignore */ }
    }
  }
}

function safeId(value, fallback = 'request') {
  const text = typeof value === 'string' ? value : ''
  const cleaned = text.replace(/[^A-Za-z0-9._-]/g, '_').slice(0, 96)
  return cleaned || fallback
}

function clip(text, limit) {
  const value = typeof text === 'string' ? text : ''
  const max = Number.isFinite(limit) && limit > 0 ? Math.floor(limit) : DEFAULT_SUMMARY_CHARS
  return { text: value.length > max ? `${value.slice(0, max)}…` : value, truncated: value.length > max }
}

function textFromContent(content) {
  if (!Array.isArray(content)) return ''
  return content
    .filter(block => block && block.type === 'text' && typeof block.text === 'string')
    .map(block => block.text)
    .join('\n')
    .trim()
}

function lastEventTime(events) {
  const last = events[events.length - 1]
  return last && typeof last.time === 'number' ? new Date(last.time).toISOString() : null
}

function lastTurnEnd(events) {
  for (let i = events.length - 1; i >= 0; i -= 1) {
    if (events[i]?.type === 'turn/end') return events[i]
  }
  return null
}

function hasPending(agent) {
  try { return agent?.inbox?.hasPending === true } catch { return false }
}

function stateFrom(agent, events) {
  if (agent && agent.status === 'running') return 'running'
  const end = lastTurnEnd(events)
  const kind = end?.data?.reason?.kind
  if (kind === 'error' || kind === 'blocked') return 'error'
  return 'idle'
}

function sessionSnapshot(ctx, session) {
  let events = []
  let messages = []
  try { events = session.snapshotEvents() } catch { /* projection may be unavailable */ }
  try { messages = session.deriveMessages() } catch { /* optional */ }
  const firstUser = messages.find(message => message.role === 'user' && textFromContent(message.content))
  const title = firstUser ? clip(textFromContent(firstUser.content), 80).text : null
  const agent = ctx.agents.get(session.id)
  const boundary = (() => {
    try { return ctx.agents.turnBoundaryOf(session) } catch { return null }
  })()
  return {
    id: String(session.id),
    title,
    state: stateFrom(agent, events),
    pending: hasPending(agent),
    cwd: session.header?.cwd ?? null,
    createdAt: typeof session.header?.createdAt === 'number' ? new Date(session.header.createdAt).toISOString() : null,
    updatedAt: lastEventTime(events),
    lastTurn: boundary?.lastTurn ?? null,
    agentPreset: session.header?.agentPreset ?? null,
  }
}

function requestView(record, maxSummaryChars) {
  const summary = clip(record.summary ?? '', maxSummaryChars)
  return {
    requestId: record.requestId,
    taskId: record.taskId ?? null,
    sessionId: record.sessionId,
    state: record.state,
    acceptedAt: record.acceptedAt,
    injectedAt: record.injectedAt ?? null,
    finishedAt: record.finishedAt ?? null,
    elapsedMs: record.finishedAt ? Math.max(0, Date.parse(record.finishedAt) - Date.parse(record.acceptedAt)) : null,
    baselineSeq: record.baselineSeq ?? null,
    messageId: record.messageId ?? null,
    turn: record.turn ?? null,
    summary: summary.text,
    truncated: summary.truncated,
    logPath: record.logPath ?? null,
    turnEndReason: record.turnEndReason ?? null,
    error: record.error ?? null,
  }
}

function makeUserMessage(text) {
  return {
    id: randomUUID(),
    role: 'user',
    content: [{ type: 'text', text }],
    source: { kind: 'user' },
  }
}

class RelayBridge {
  constructor(ctx) {
    this.ctx = ctx
    this.server = null
    this.token = null
    this.tokenSource = null
    this.instanceId = null
    this.pipeName = null
    this.discoveryPath = null
    this.requests = new Map()
    this.requestsBySession = new Map()
    this.queues = new Map()
    this.active = new Map()
    this.idleWaiters = new Set()
    this.closed = false
  }

  start() {
    const token = readToken()
    this.token = token.token
    this.tokenSource = token.source
    this.instanceId = safeId(process.env.DSH_RELAY_INSTANCE || `desktop-${process.pid}`, `desktop-${process.pid}`)
    this.pipeName = `\\\\.\\pipe\\dsh-relay-${this.instanceId}`
    ensureDir(discoveryDir())
    ensureDir(logDir())
    cleanupStaleDiscovery()
    this.writeDiscovery(token)
    this.server = createServer(socket => this.accept(socket))
    this.server.on('error', error => console.error('dsh-relay-bridge: pipe error:', error?.message || error))
    this.server.listen(this.pipeName, () => console.error(`dsh-relay-bridge: listening ${this.pipeName}`))
    return () => this.stop()
  }

  writeDiscovery(token) {
    const descriptor = {
      protocol: PROTOCOL,
      instanceId: this.instanceId,
      pid: process.pid,
      transport: 'pipe',
      endpoint: this.pipeName,
      startedAt: isoNow(),
      dshVersion: dshVersion(),
      bridgeVersion: BRIDGE_VERSION,
      capabilities: ['sessions', 'send', 'status', 'abort', 'wait', 'log'],
      auth: token.source === 'file' ? { kind: 'file', path: token.path } : { kind: 'env', name: 'DSH_RELAY_TOKEN' },
    }
    this.discoveryPath = join(discoveryDir(), `${this.instanceId}.json`)
    const tmp = `${this.discoveryPath}.tmp-${process.pid}`
    writeFileSync(tmp, `${JSON.stringify(descriptor, null, 2)}\n`)
    try { if (existsSync(this.discoveryPath)) unlinkSync(this.discoveryPath) } catch { /* stale file */ }
    renameSync(tmp, this.discoveryPath)
  }

  stop() {
    this.closed = true
    for (const request of this.requests.values()) {
      if (!TERMINAL.has(request.state)) request.state = 'unknown'
    }
    this.server?.close()
    try { if (this.discoveryPath && existsSync(this.discoveryPath)) unlinkSync(this.discoveryPath) } catch { /* best effort */ }
  }

  accept(socket) {
    let buffer = ''
    socket.setEncoding('utf8')
    socket.on('data', chunk => {
      buffer += chunk
      if (Buffer.byteLength(buffer, 'utf8') > MAX_BODY_BYTES) {
        socket.destroy()
        return
      }
      let index
      while ((index = buffer.indexOf('\n')) >= 0) {
        const line = buffer.slice(0, index).trim()
        buffer = buffer.slice(index + 1)
        if (!line) continue
        void this.handleLine(socket, line)
      }
    })
    socket.on('error', error => console.error('dsh-relay-bridge: socket error:', error?.message || error))
  }

  async handleLine(socket, line) {
    let request
    try {
      request = JSON.parse(line)
    } catch {
      this.reply(socket, null, null, { code: 'INVALID_REQUEST', message: 'invalid JSON' })
      return
    }
    try {
      const auth = request?.auth?.token ?? request?.params?.auth?.token
      if (!tokenMatches(this.token, auth)) {
        this.reply(socket, request.id, null, { code: 'UNAUTHORIZED', message: 'invalid relay token' })
        return
      }
      const result = await this.dispatch(request.method, request.params ?? {})
      this.reply(socket, request.id, result, null)
    } catch (error) {
      this.reply(socket, request?.id ?? null, null, {
        code: error?.code || 'EXECUTION_ERROR',
        message: String(error?.message || error),
      })
    }
  }

  reply(socket, id, result, failure) {
    const message = failure
      ? { jsonrpc: '2.0', id, error: { code: -32000, message: failure.message, data: { code: failure.code } } }
      : { jsonrpc: '2.0', id, result }
    socket.write(`${JSON.stringify(message)}\n`)
  }

  fail(code, message) {
    const error = new Error(message)
    error.code = code
    throw error
  }

  async dispatch(method, params) {
    switch (method) {
      case 'health': return this.health()
      case 'sessions.list': return { sessions: this.listSessions(params) }
      case 'sessions.status': return this.sessionStatus(params)
      case 'requests.create': return this.createRequest(params)
      case 'requests.get': return this.getRequest(params)
      case 'requests.abort': return this.abortRequest(params)
      default: this.fail('UNSUPPORTED_PROTOCOL', `unknown method: ${method}`)
    }
  }

  health() {
    return {
      ok: true,
      protocol: PROTOCOL,
      bridgeVersion: BRIDGE_VERSION,
      dshVersion: dshVersion(),
      instanceId: this.instanceId,
      capabilities: ['sessions', 'send', 'status', 'abort', 'wait', 'log'],
    }
  }

  listSessions(params) {
    const limit = Number.isFinite(params.limit) ? Math.max(1, Math.min(200, Math.floor(params.limit))) : 50
    return this.ctx.sessions.list().slice(0, limit).map(session => sessionSnapshot(this.ctx, session))
  }

  getSession(sessionId) {
    if (typeof sessionId !== 'string' || !sessionId) this.fail('INVALID_REQUEST', 'sessionId is required')
    const session = this.ctx.sessions.get(sessionId)
    if (!session) this.fail('SESSION_NOT_FOUND', `session ${sessionId} is not live`)
    const agent = this.ctx.agents.get(sessionId)
    if (!agent) this.fail('SESSION_NOT_FOUND', `session ${sessionId} has no live agent`)
    return { session, agent }
  }

  sessionStatus(params) {
    const { session } = this.getSession(params.sessionId)
    const snapshot = sessionSnapshot(this.ctx, session)
    const candidates = this.requestsBySession.get(String(session.id)) ?? []
    const filtered = params.taskId
      ? candidates.filter(record => record.taskId === params.taskId)
      : candidates
    const latest = filtered[filtered.length - 1]
    return {
      session: snapshot,
      request: latest ? requestView(latest, params.maxSummaryChars) : null,
    }
  }

  createRequest(params) {
    const { session, agent } = this.getSession(params.sessionId)
    if (typeof params.text !== 'string' || !params.text.trim()) this.fail('INVALID_REQUEST', 'text is required')
    if (params.text.length > MAX_TEXT_CHARS) this.fail('PAYLOAD_TOO_LARGE', 'text exceeds limit')
    const onBusy = params.onBusy === 'queue' ? 'queue' : 'reject'
    const requestId = safeId(params.requestId || params.taskId || randomUUID(), randomUUID())
    if (this.requests.has(requestId)) return requestView(this.requests.get(requestId), params.maxSummaryChars)
    if (onBusy === 'reject' && (agent.status === 'running' || hasPending(agent))) {
      this.fail('SESSION_BUSY', `session ${session.id} is running or has pending input`)
    }
    const timeoutMs = Number.isFinite(params.timeoutMs)
      ? Math.max(1_000, Math.min(3_600_000, Math.floor(params.timeoutMs)))
      : DEFAULT_TIMEOUT_MS
    const record = {
      requestId,
      taskId: typeof params.taskId === 'string' ? params.taskId : null,
      sessionId: String(session.id),
      text: params.text,
      includeHeader: params.includeHeader !== false,
      includeReceipt: params.includeReceipt !== false,
      state: 'queued',
      acceptedAt: isoNow(),
      timeoutMs,
      summary: '',
      logPath: null,
      error: null,
      timer: null,
    }
    this.requests.set(requestId, record)
    const list = this.requestsBySession.get(record.sessionId) ?? []
    list.push(record)
    this.requestsBySession.set(record.sessionId, list)
    this.armTimeout(record)
    const queue = this.queues.get(record.sessionId) ?? []
    queue.push(record)
    this.queues.set(record.sessionId, queue)
    this.schedule(record.sessionId)
    return requestView(record, params.maxSummaryChars)
  }

  armTimeout(record) {
    record.timer = setTimeout(() => {
      if (TERMINAL.has(record.state)) return
      record.state = 'timeout'
      record.finishedAt = isoNow()
      record.summary = 'request timed out before completion'
      this.writeLog(record)
      this.removeQueued(record)
      this.active.delete(record.sessionId)
      this.schedule(record.sessionId)
    }, record.timeoutMs)
    record.timer.unref?.()
  }

  schedule(sessionId) {
    if (this.closed || this.active.has(sessionId)) return
    const queue = this.queues.get(sessionId)
    if (!queue?.length) return
    while (queue.length && TERMINAL.has(queue[0].state)) queue.shift()
    if (!queue.length) return
    let agent
    try { ({ agent } = this.getSession(sessionId)) } catch (error) {
      for (const record of queue.splice(0)) {
        record.state = 'error'
        record.finishedAt = isoNow()
        record.error = { code: error.code || 'EXECUTION_ERROR', message: error.message }
        this.writeLog(record)
      }
      return
    }
    if (agent.status === 'running' || hasPending(agent)) {
      this.waitReady(sessionId)
      return
    }
    const record = queue.shift()
    this.active.set(sessionId, record)
    this.inject(record, agent)
  }

  waitReady(sessionId) {
    if (this.idleWaiters.has(sessionId)) return
    this.idleWaiters.add(sessionId)
    const tick = () => {
      if (this.closed) {
        this.idleWaiters.delete(sessionId)
        return
      }
      const queue = this.queues.get(sessionId)
      if (!queue?.length) {
        this.idleWaiters.delete(sessionId)
        return
      }
      let agent
      try { ({ agent } = this.getSession(sessionId)) } catch {
        this.idleWaiters.delete(sessionId)
        return
      }
      if (agent.status !== 'running' && !hasPending(agent)) {
        this.idleWaiters.delete(sessionId)
        this.schedule(sessionId)
        return
      }
      setTimeout(tick, 200).unref?.()
    }
    setTimeout(tick, 200).unref?.()
  }

  removeQueued(record) {
    const queue = this.queues.get(record.sessionId)
    if (!queue) return
    const index = queue.indexOf(record)
    if (index >= 0) queue.splice(index, 1)
  }

  inject(record, agent) {
    if (TERMINAL.has(record.state)) return
    if (hasPending(agent)) {
      record.state = 'queued'
      const queue = this.queues.get(record.sessionId) ?? []
      queue.unshift(record)
      this.queues.set(record.sessionId, queue)
      this.active.delete(record.sessionId)
      this.waitReady(record.sessionId)
      return
    }
    const session = agent.session
    const header = record.includeHeader
      ? `[ORCHESTRATOR:Gemini-Neon | task_id=${record.taskId || record.requestId}]\n`
      : ''
    const receipt = record.includeReceipt
      ? '\n\nAt the end, append a short RESULT block with changed files, verification commands/results, and blockers.'
      : ''
    const text = `${header}${record.text}${receipt}`
    const message = makeUserMessage(text)
    record.baselineSeq = Number(session.seq)
    record.messageId = String(message.id)
    record.injectedAt = isoNow()
    record.state = 'injected'
    try {
      agent.followup(message)
    } catch (error) {
      record.state = 'error'
      record.finishedAt = isoNow()
      record.error = { code: 'EXECUTION_ERROR', message: String(error?.message || error) }
      this.active.delete(record.sessionId)
      this.writeLog(record)
      this.schedule(record.sessionId)
      return
    }
    Promise.resolve()
      .then(() => (typeof agent.whenIdle === 'function' ? agent.whenIdle() : Promise.resolve()))
      .then(() => this.finish(record, agent))
      .catch(error => this.finish(record, agent, error))
  }

  finish(record, agent, failure) {
    if (TERMINAL.has(record.state)) return
    if (record.timer) clearTimeout(record.timer)
    const session = agent?.session
    let events = []
    try { events = session ? session.snapshotEvents().filter(event => Number(event.seq) > Number(record.baselineSeq)) : [] } catch { /* use empty */ }
    const end = lastTurnEnd(events)
    const assistants = events
      .filter(event => event.type === 'assistant/message')
      .map(event => textFromContent(event.data?.message?.content))
      .filter(Boolean)
    record.summary = assistants[assistants.length - 1] || ''
    record.turn = end?.data?.turn ?? null
    record.turnEndReason = end?.data?.reason ?? null
    record.finishedAt = isoNow()
    const kind = end?.data?.reason?.kind
    if (failure) {
      record.state = 'error'
      record.error = { code: 'EXECUTION_ERROR', message: String(failure?.message || failure) }
    } else if (kind === 'error' || kind === 'blocked') {
      record.state = 'error'
      record.error = { code: 'EXECUTION_ERROR', message: `turn ended with ${kind}` }
    } else if (kind === 'aborted') {
      record.state = 'aborted'
    } else {
      record.state = 'completed'
    }
    this.writeLog(record)
    this.active.delete(record.sessionId)
    this.schedule(record.sessionId)
  }

  getRequest(params) {
    const record = this.requests.get(params.requestId)
    if (!record) this.fail('REQUEST_UNKNOWN', `unknown request ${params.requestId}`)
    return requestView(record, params.maxSummaryChars)
  }

  abortRequest(params) {
    const record = params.requestId
      ? this.requests.get(params.requestId)
      : (this.requestsBySession.get(params.sessionId) ?? []).at(-1)
    if (!record) this.fail('REQUEST_UNKNOWN', 'no request to abort')
    if (TERMINAL.has(record.state)) return requestView(record, params.maxSummaryChars)
    if (record.state === 'queued') {
      const queue = this.queues.get(record.sessionId) ?? []
      const index = queue.indexOf(record)
      if (index >= 0) queue.splice(index, 1)
      record.state = 'aborted'
      record.finishedAt = isoNow()
      this.writeLog(record)
      return requestView(record, params.maxSummaryChars)
    }
    try {
      const { agent } = this.getSession(record.sessionId)
      agent.cancel?.({ kind: 'user' }, { keepInbox: false })
    } catch (error) {
      record.error = { code: error.code || 'EXECUTION_ERROR', message: error.message }
    }
    record.state = 'aborted'
    record.finishedAt = isoNow()
    if (record.timer) clearTimeout(record.timer)
    this.writeLog(record)
    this.active.delete(record.sessionId)
    this.schedule(record.sessionId)
    return requestView(record, params.maxSummaryChars)
  }

  writeLog(record) {
    try {
      ensureDir(logDir())
      const stamp = record.acceptedAt.replace(/[^0-9]/g, '').slice(0, 14)
      const path = join(logDir(), `${stamp}-${safeId(record.requestId)}.json`)
      let events = []
      try {
        const { agent } = this.getSession(record.sessionId)
        events = agent.session.snapshotEvents().filter(event => Number(event.seq) > Number(record.baselineSeq ?? 0))
      } catch { /* session may have closed */ }
      writeFileSync(path, `${JSON.stringify({
        request: { ...requestView(record, 100_000), text: record.text },
        events,
      }, null, 2)}\n`)
      record.logPath = path
    } catch (error) {
      console.error('dsh-relay-bridge: log write failed:', error?.message || error)
    }
  }
}

export const inject = ['agents', 'sessions']

export function apply(ctx) {
  ctx.effect(() => new RelayBridge(ctx).start(), 'dsh-relay-bridge')
}
