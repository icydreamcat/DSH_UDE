import http from 'node:http'
import { execFile, spawn } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { promisify } from 'node:util'
import z from '@deepseek-ai/schemastery'
import { runFontPipeline } from './font-pipeline.mjs'

const execFileAsync = promisify(execFile)
const BRIDGE_PORT = 43117
const RECORDER_PORT = 43118
let recorderDaemon = undefined
let controlPlaneChild = undefined
const BRIDGE_HOST = '127.0.0.1'

/**
 * UDE settings are profile defaults. They are volatile so the Settings form can
 * edit them in place; engine consumers read them when a new job/session starts.
 */
export const Config = z.object({
  workspace: z.string().default('').description('UDE workspace path; blank uses UDE_WORKSPACE').volatile(),
  output: z.string().default('').description('Output path override').volatile(),
  cache: z.string().default('').description('Cache path override').volatile(),
  ffmpeg: z.string().default('').description('FFmpeg executable path').volatile(),
  vulkanDll: z.string().default('').description('Vulkan backend DLL path').volatile(),
  designMode: z.string().default('simple').description('Default mode: simple (DSH lazy), pro (UDE Studio) or free').volatile(),
  planLock: z.boolean().default(true).description('Require an accepted manifest before live-document writes').volatile(),
  blockStrategy: z.string().default('single').description('single (A), pool (B) or split (Designer→Executor) block design strategy').volatile(),
  blockWorkers: z.number().min(2).max(6).default(3).description('Persistent design workers for pool mode').volatile(),
  blockMaxDepth: z.number().min(1).max(5).default(3).description('Maximum block nesting depth').volatile(),
  blockMaxWidth: z.number().min(2).max(8).default(5).description('Maximum blocks per level').volatile(),
  controlPlaneUrl: z.string().default('http://127.0.0.1:43120').description('UDE Control Plane URL (ude serve)').volatile(),
  supervisionMode: z.string().default('auto').description('auto, confirm_lead or confirm_final').volatile(),
  maxLayersPerBlock: z.number().min(10).max(200).default(65).description('Maximum layers per isolated block').volatile(),
  maxParallelWorkers: z.number().min(1).max(12).default(3).description('Max parallel cross-harness workers').volatile(),
  autoSpawnOnDispatch: z.boolean().default(false).description('Auto-spawn workers when dispatching').volatile(),
  routeLead: z.string().default('dsh').description('Harness route for Design Lead').volatile(),
  routeSpecialist: z.string().default('dsh').description('Harness route for Specialist').volatile(),
  routeBlockDesigner: z.string().default('dsh').description('Harness route for Block Designer').volatile(),
  routeBlockExecutor: z.string().default('dsh').description('Harness route for Block Executor').volatile(),
  routeReviewer: z.string().default('dsh').description('Harness route for Visual Reviewer').volatile(),
  routePm: z.string().default('dsh').description('Harness route for PM').volatile(),
  modelLead: z.string().default('').description('Model override for Design Lead').volatile(),
  modelSpecialist: z.string().default('').description('Model override for Specialist').volatile(),
  modelBlockDesigner: z.string().default('').description('Model override for Block Designer').volatile(),
  modelBlockExecutor: z.string().default('').description('Model override for Block Executor').volatile(),
  modelReviewer: z.string().default('').description('Model override for Visual Reviewer').volatile(),
  cpuCores: z.number().min(1).max(64).default(8).description('CPU worker pool size').volatile(),
  gpuMode: z.string().default('auto').description('auto, discrete or integrated').volatile(),
  gpuMemoryMb: z.number().min(64).max(65536).default(4096).description('GPU texture memory budget in MB').volatile(),
  rtMode: z.string().default('off').description('off, engine or vulkan').volatile(),
  rtIntensity: z.number().min(0).max(1).default(0.5).description('Ray-traced / raster blend ratio').volatile(),
  spp: z.number().min(1).max(4096).default(16).description('Samples per pixel').volatile(),
  canvasPreset: z.string().default('1080p').description('1080p or 4k canvas preset').volatile(),
  recordingSource: z.string().default('desktop').description('Default recording source id from the live source list').volatile(),
  recordingAudio: z.string().default('none').description('Default audio device id, or none').volatile(),
  recordingCodec: z.string().default('h264').description('Default recording codec').volatile(),
  recordingBitrate: z.number().min(100).max(100000).default(12000).description('Default bitrate in kbps').volatile(),
  recordingOutput: z.string().default('output/recordings').description('Default recording folder').volatile(),
  aiAllowed: z.boolean().default(false).description('Allow AI tools to start recording').volatile(),
  assetRoots: z.array(z.string()).default([]).description('Additional asset roots').volatile(),
  imageProvider: z.string().default('').description('Image generation provider id').volatile(),
  videoProvider: z.string().default('').description('Video generation provider id').volatile(),
})

export const inject = ['settings']

function readConfig(config, key) {
  const value = config?.[key]
  return value && typeof value.get === 'function' ? value.get() : value
}

function hasUdeWorkspace(root) {
  if (!root) return false
  return [
    `${root}\\tools\\bin\\ude.exe`,
    `${root}\\output\\build\\engine\\release\\ude.exe`,
    `${root}\\tools\\bin\\ffmpeg.exe`,
  ].some((candidate) => existsSync(candidate))
}

function workspacePath(config) {
  const configured = readConfig(config, 'workspace')
  const candidates = [
    configured,
    process.env.PWD,
    process.env.INIT_CWD,
    process.cwd(),
    process.env.UDE_WORKSPACE,
  ].filter(Boolean)
  return candidates.find((candidate) => hasUdeWorkspace(candidate)) || configured || process.env.UDE_WORKSPACE || process.cwd()
}

function ffmpegPath(config) {
  const explicit = readConfig(config, 'ffmpeg')
  if (explicit) return explicit
  const root = workspacePath(config)
  const local = root ? `${root}\\tools\\bin\\ffmpeg.exe` : ''
  if (local && existsSync(local)) return local
  return process.env.FFMPEG_PATH || 'ffmpeg'
}

async function listWindows() {
  if (process.platform !== 'win32') return []
  const script = [
    '[Console]::OutputEncoding = [System.Text.Encoding]::UTF8;',
    'Get-Process | Where-Object { $_.MainWindowTitle } |',
    'Select-Object -First 80 Id,MainWindowTitle | ConvertTo-Json -Compress',
  ].join(' ')
  try {
    const { stdout } = await execFileAsync('powershell.exe', [
      '-NoProfile', '-Command', script,
    ], { windowsHide: true, timeout: 8000, maxBuffer: 1024 * 1024 })
    if (!stdout.trim()) return []
    const parsed = JSON.parse(stdout)
    const rows = Array.isArray(parsed) ? parsed : [parsed]
    return rows
      .filter((row) => row?.MainWindowTitle)
      .map((row) => ({
        id: `window:${row.MainWindowTitle}`,
        name: row.MainWindowTitle,
        pid: row.Id,
      }))
  } catch {
    return []
  }
}

async function listAudio(config) {
  if (process.platform !== 'win32') return []
  try {
    const result = await execFileAsync(ffmpegPath(config), [
      '-hide_banner', '-list_devices', 'true', '-f', 'dshow', '-i', 'dummy',
    ], { windowsHide: true, timeout: 8000, maxBuffer: 1024 * 1024 })
    const text = `${result.stderr || ''}\n${result.stdout || ''}`
    const devices = []
    for (const line of text.split(/\r?\n/)) {
      if (!line.includes('(audio)')) continue
      const match = line.match(/"([^"]+)"/)
      if (match) devices.push({ id: match[1], name: match[1] })
    }
    return devices
  } catch (error) {
    const text = `${error?.stderr || ''}\n${error?.stdout || ''}`
    const devices = []
    for (const line of text.split(/\r?\n/)) {
      if (!line.includes('(audio)')) continue
      const match = line.match(/"([^"]+)"/)
      if (match) devices.push({ id: match[1], name: match[1] })
    }
    if (devices.length > 0) return devices
    // Fallback when FFmpeg is not reachable: list Windows audio endpoints. These
    // names are for configuration display; the recorder still validates the
    // actual dshow device before starting.
    try {
      const ps = await execFileAsync('powershell.exe', [
        '-NoProfile', '-Command',
        '[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [Console]::OutputEncoding; Get-PnpDevice -Class AudioEndpoint -Status OK | Select-Object -ExpandProperty FriendlyName',
      ], { windowsHide: true, timeout: 8000, maxBuffer: 1024 * 1024 })
      return String(ps.stdout || '').split(/\r?\n/).map((line) => line.trim()).filter(Boolean)
        .map((name) => ({ id: name, name, fallback: true }))
    } catch {
      return devices
    }
  }
}

async function sourceSnapshot(config) {
  const [windows, audio] = await Promise.all([listWindows(), listAudio(config)])
  return {
    ok: true,
    bridge: `http://${BRIDGE_HOST}:${BRIDGE_PORT}`,
    displays: [{ id: 'desktop', name: 'Entire desktop' }],
    windows,
    audio: [{ id: 'none', name: 'No audio' }, ...audio],
    workspace: workspacePath(config),
    ffmpeg: ffmpegPath(config),
    scannedAt: Date.now(),
  }
}


function recorderCommand(config) {
  const explicit = process.env.UDE_RECORDER_EXE
  const root = workspacePath(config)
  const candidates = [
    explicit,
    root ? `${root}\\output\\build\\engine\\release\\ude-recorder.exe` : '',
    root ? `${root}\\tools\\bin\\ude-recorder.exe` : '',
    root ? `${root}\\output\\build\\engine\\release\\ude.exe` : '',
    root ? `${root}\\tools\\bin\\ude.exe` : '',
  ].filter(Boolean)
  const exe = candidates.find((candidate) => existsSync(candidate))
  if (!exe) return undefined
  return exe.toLowerCase().endsWith('ude-recorder.exe')
    ? { exe, args: ['--port', String(RECORDER_PORT), '--workspace', workspacePath(config)] }
    : { exe, args: ['recorder', 'serve', '--port', String(RECORDER_PORT), '--workspace', workspacePath(config)] }
}

async function recorderReady() {
  try {
    const response = await fetch(`http://127.0.0.1:${RECORDER_PORT}/status`)
    return response.ok
  } catch {
    return false
  }
}

async function ensureRecorderDaemon(config) {
  if (await recorderReady()) return true
  if (recorderDaemon !== undefined) return false
  const command = recorderCommand(config)
  if (!command) return false
  recorderDaemon = spawn(command.exe, command.args, {
    detached: true,
    stdio: 'ignore',
    windowsHide: true,
  })
  recorderDaemon.unref()
  for (let attempt = 0; attempt < 20; attempt += 1) {
    await new Promise((resolve) => setTimeout(resolve, 150))
    if (await recorderReady()) return true
  }
  return false
}

async function proxyRecorder(config, path, method, body) {
  if (!(await ensureRecorderDaemon(config))) {
    return { ok: false, error: 'recorder service unavailable; set a workspace containing tools/bin/ude.exe' }
  }
  const target = `http://127.0.0.1:${RECORDER_PORT}${path.replace(/^\/recording/, '')}`
  const response = await fetch(target, {
    method,
    headers: method === 'POST' ? { 'Content-Type': 'application/json' } : undefined,
    body: method === 'POST' ? body : undefined,
  })
  return await response.json()
}


const CONTROL_PLANE_TIMEOUT_MS = 2500

function controlPlaneBaseUrl(config) {
  const raw = String(readConfig(config, 'controlPlaneUrl') || '').trim()
  return (raw || 'http://127.0.0.1:43120').replace(/\/+$/, '')
}

function normalizeDesignMode(raw) {
  const value = String(raw || '').trim().toLowerCase()
  if (value === 'rules' || !value) return 'simple'
  if (value === 'tool') return 'pro'
  return value
}

function buildSettingsSnapshot(config) {
  const assetRoots = readConfig(config, 'assetRoots')
  const routePm = readConfig(config, 'routePm') || 'dsh'
  const routeLead = readConfig(config, 'routeLead') || 'dsh'
  const routeSpecialist = readConfig(config, 'routeSpecialist') || 'dsh'
  const routeBlockDesigner = readConfig(config, 'routeBlockDesigner') || 'dsh'
  const routeBlockExecutor = readConfig(config, 'routeBlockExecutor') || 'dsh'
  const routeReviewer = readConfig(config, 'routeReviewer') || 'dsh'
  const modelLead = readConfig(config, 'modelLead') || ''
  const modelSpecialist = readConfig(config, 'modelSpecialist') || ''
  const modelBlockDesigner = readConfig(config, 'modelBlockDesigner') || ''
  const modelBlockExecutor = readConfig(config, 'modelBlockExecutor') || ''
  const modelReviewer = readConfig(config, 'modelReviewer') || ''
  return {
    schemaVersion: 2,
    source: 'profile',
    workspace: readConfig(config, 'workspace') || '',
    output: readConfig(config, 'output') || '',
    cache: readConfig(config, 'cache') || '',
    ffmpeg: readConfig(config, 'ffmpeg') || '',
    vulkanDll: readConfig(config, 'vulkanDll') || '',
    designMode: normalizeDesignMode(readConfig(config, 'designMode')),
    planLock: readConfig(config, 'planLock') !== false,
    blockStrategy: readConfig(config, 'blockStrategy') || 'single',
    blockWorkers: readConfig(config, 'blockWorkers') ?? 3,
    blockMaxDepth: readConfig(config, 'blockMaxDepth') ?? 3,
    blockMaxWidth: readConfig(config, 'blockMaxWidth') ?? 5,
    supervisionMode: readConfig(config, 'supervisionMode') || 'auto',
    maxLayersPerBlock: readConfig(config, 'maxLayersPerBlock') ?? 65,
    concurrency: {
      maxParallelWorkers: readConfig(config, 'maxParallelWorkers') ?? 3,
      autoSpawnOnDispatch: readConfig(config, 'autoSpawnOnDispatch') === true,
    },
    roleRoutes: {
      lead: routeLead,
      specialist: routeSpecialist,
      blockDesigner: routeBlockDesigner,
      blockExecutor: routeBlockExecutor,
      reviewer: routeReviewer,
      pm: routePm,
    },
    agentProfiles: {
      pm: { harness: routePm },
      lead: { harness: routeLead, model: modelLead },
      specialist: { harness: routeSpecialist, model: modelSpecialist },
      blockDesigner: { harness: routeBlockDesigner, model: modelBlockDesigner },
      blockExecutor: { harness: routeBlockExecutor, model: modelBlockExecutor },
      reviewer: { harness: routeReviewer, model: modelReviewer },
    },
    controlPlane: {
      url: controlPlaneBaseUrl(config),
    },
    canvasPreset: readConfig(config, 'canvasPreset') || '1080p',
    cpuCores: readConfig(config, 'cpuCores') ?? 8,
    gpuMode: readConfig(config, 'gpuMode') || 'auto',
    gpuMemoryMb: readConfig(config, 'gpuMemoryMb') ?? 4096,
    rtMode: readConfig(config, 'rtMode') || 'off',
    rtIntensity: readConfig(config, 'rtIntensity') ?? 0.5,
    spp: readConfig(config, 'spp') ?? 16,
    recording: {
      source: readConfig(config, 'recordingSource') || 'desktop',
      audio: readConfig(config, 'recordingAudio') || 'none',
      codec: readConfig(config, 'recordingCodec') || 'h264',
      bitrateKbps: readConfig(config, 'recordingBitrate') ?? 12000,
      output: readConfig(config, 'recordingOutput') || 'output/recordings',
      aiAllowed: readConfig(config, 'aiAllowed') === true,
    },
    assetRoots: Array.isArray(assetRoots) ? assetRoots : [],
    imageProvider: readConfig(config, 'imageProvider') || '',
    videoProvider: readConfig(config, 'videoProvider') || '',
    updatedAt: Date.now(),
  }
}

function stripPatchMeta(payload) {
  if (!payload || typeof payload !== 'object' || Array.isArray(payload)) return {}
  const { schemaVersion, revision, source, updatedAt, controlPlane, ...rest } = payload
  return rest
}

async function fetchControlPlaneJson(url, options = {}) {
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), CONTROL_PLANE_TIMEOUT_MS)
  try {
    const response = await fetch(url, { ...options, signal: controller.signal })
    const text = await response.text()
    let data = null
    if (text) {
      try {
        data = JSON.parse(text)
      } catch {
        data = { raw: text }
      }
    }
    if (!response.ok) {
      return { ok: false, online: true, status: response.status, error: data?.error || `HTTP ${response.status}`, data }
    }
    return { ok: true, online: true, status: response.status, data }
  } catch (error) {
    return { ok: false, online: false, error: String(error?.message || error) }
  } finally {
    clearTimeout(timer)
  }
}

async function fetchControlPlaneStatus(config) {
  const base = controlPlaneBaseUrl(config)
  const [health, settings] = await Promise.all([
    fetchControlPlaneJson(`${base}/health`),
    fetchControlPlaneJson(`${base}/api/settings`),
  ])
  if (!health.online && !settings.online) {
    return {
      ok: false,
      online: false,
      url: base,
      error: health.error || settings.error || 'control plane unreachable',
    }
  }
  return {
    ok: health.ok && settings.ok,
    online: health.online || settings.online,
    url: base,
    health: health.data || null,
    settings: settings.data?.settings || settings.data || null,
    error: !health.ok ? health.error : (!settings.ok ? settings.error : ''),
  }
}

async function pushSettingsToControlPlane(config, bodyOverride) {
  const base = controlPlaneBaseUrl(config)
  let payload = buildSettingsSnapshot(config)
  if (typeof bodyOverride === 'string' && bodyOverride.trim()) {
    try {
      payload = JSON.parse(bodyOverride)
    } catch (error) {
      return { ok: false, online: false, url: base, error: `invalid JSON body: ${error?.message || error}` }
    }
  } else if (bodyOverride && typeof bodyOverride === 'object') {
    payload = bodyOverride
  }
  const patch = stripPatchMeta(payload)
  const result = await fetchControlPlaneJson(`${base}/api/settings`, {
    method: 'PATCH',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(patch),
  })
  if (!result.ok) {
    return { ok: false, online: result.online, url: base, error: result.error }
  }
  return {
    ok: true,
    online: true,
    url: base,
    settings: result.data?.settings || result.data || null,
  }
}

function resolveKnowledgeDir(root) {
  if (!root) return undefined
  const candidates = [
    join(root, 'knowledge'),
    join(dirname(root), 'repo', 'knowledge'),
  ]
  return candidates.find((dir) => existsSync(join(dir, 'index.json')))
}

function parseControlPlanePort(urlStr) {
  try {
    const parsed = new URL(String(urlStr || '').trim() || 'http://127.0.0.1:43120')
    const port = Number(parsed.port)
    if (Number.isInteger(port) && port > 0 && port <= 65535) return port
  } catch { /* ignore invalid url */ }
  return 43120
}

async function ensureControlPlane(config, { openStudio = false } = {}) {
  const base = controlPlaneBaseUrl(config)
  const studioUrl = `${base}/studio`
  const status = await fetchControlPlaneStatus(config)
  if (status.online) {
    return { ok: true, online: true, started: false, controlPlaneUrl: base, studioUrl }
  }
  const exe = udeExecutable(config)
  if (!exe) {
    return { ok: false, online: false, error: 'ude executable not found' }
  }
  const ws = workspacePath(config)
  const port = parseControlPlanePort(base)
  const args = ['serve', '--port', String(port), '--workspace', ws]
  if (openStudio === true) args.push('--open')
  const env = { ...process.env, UDE_WORKSPACE: ws }
  const knowledgeDir = resolveKnowledgeDir(ws)
  if (knowledgeDir) env.UDE_KNOWLEDGE_DIR = knowledgeDir
  try {
    const child = spawn(exe, args, {
      cwd: ws,
      env,
      detached: true,
      stdio: 'ignore',
      windowsHide: true,
    })
    child.unref()
    controlPlaneChild = child
  } catch (error) {
    return { ok: false, online: false, error: String(error?.message || error) }
  }
  for (let attempt = 0; attempt < 25; attempt += 1) {
    await new Promise((resolve) => setTimeout(resolve, 160))
    const health = await fetchControlPlaneJson(`${base}/health`)
    if (health.online && health.ok) {
      await pushSettingsToControlPlane(config)
      return {
        ok: true,
        online: true,
        started: true,
        pid: controlPlaneChild?.pid,
        controlPlaneUrl: base,
        studioUrl,
      }
    }
  }
  return {
    ok: false,
    online: false,
    started: true,
    pid: controlPlaneChild?.pid,
    controlPlaneUrl: base,
    studioUrl,
    error: 'control plane did not become healthy in time',
  }
}

function stopControlPlane() {
  const child = controlPlaneChild
  if (!child || child.killed) {
    controlPlaneChild = undefined
    return { ok: true, stopped: false }
  }
  try {
    child.kill()
  } catch { /* process may already have exited */ }
  controlPlaneChild = undefined
  return { ok: true, stopped: true }
}

async function pullSettingsFromControlPlane(config) {
  const base = controlPlaneBaseUrl(config)
  const result = await fetchControlPlaneJson(`${base}/api/settings`)
  if (!result.ok) {
    return { ok: false, online: result.online, url: base, error: result.error }
  }
  return {
    ok: true,
    online: true,
    url: base,
    settings: result.data?.settings || result.data || null,
  }
}

function writeSettingsSnapshot(config) {
  const root = workspacePath(config)
  if (!root) return
  const cache = `${root}\\cache`
  try {
    mkdirSync(cache, { recursive: true })
    const snapshot = buildSettingsSnapshot(config)
    writeFileSync(`${cache}\\ude-settings.json`, JSON.stringify(snapshot, null, 2), 'utf8')
    writeFileSync(
      `${cache}\\recording-policy.json`,
      JSON.stringify({ aiAllowed: snapshot.recording.aiAllowed }, null, 2),
      'utf8',
    )
  } catch (error) {
    console.error('UDE settings snapshot failed', error?.message || error)
  }
}



let fontJob = { status: 'idle', startedAt: 0, finishedAt: 0, error: '', log: '' }

function udeExecutable(config) {
  const root = workspacePath(config)
  const candidates = [
    process.env.UDE_EXE,
    root ? `${root}\\tools\\bin\\ude.exe` : '',
    root ? `${root}\\output\\build\\engine\\release\\ude.exe` : '',
  ].filter(Boolean)
  return candidates.find((candidate) => existsSync(candidate))
}

function fontDirectory(config) {
  const root = workspacePath(config)
  return root ? `${root}\\cache\\fonts` : ''
}

function readJson(path, fallback) {
  try { return JSON.parse(readFileSync(path, 'utf8')) } catch { return fallback }
}

function fontStatus(config) {
  const directory = fontDirectory(config)
  const inventory = directory ? readJson(`${directory}\\inventory.json`, null) : null
  const pipeline = directory ? readJson(`${directory}\\pipeline.json`, null) : null
  const error = pipeline?.error || fontJob.error || ''
  return {
    ok: true,
    job: fontJob,
    directory,
    familyCount: inventory?.families ?? 0,
    pageCount: inventory?.pages ?? 0,
    phase: pipeline?.phase || 'idle',
    reviewed: pipeline?.reviewed ?? 0,
    total: pipeline?.total ?? 0,
    failure: error,
    networkUnstable: Boolean(pipeline?.phase === 'failed' && /transport|timeout|network|JSON|ECONN|fetch failed/i.test(error)),
    builtAt: inventory ? statSync(`${directory}\\inventory.json`).mtimeMs : 0,
  }
}

function startFontBuild(ctx, config, limit) {
  if (fontJob.status === 'running') return fontStatus(config)
  const exe = udeExecutable(config)
  const directory = fontDirectory(config)
  if (!exe || !directory) {
    fontJob = { status: 'failed', startedAt: Date.now(), finishedAt: Date.now(), error: 'ude executable not found; set a workspace containing tools/bin/ude.exe', log: '' }
    return fontStatus(config)
  }
  fontJob = { status: 'running', startedAt: Date.now(), finishedAt: 0, error: '', log: '' }
  const child = spawn(exe, ['font-catalog', '--output', directory], {
    cwd: workspacePath(config),
    env: { ...process.env, UDE_WORKSPACE: workspacePath(config) },
    windowsHide: true,
  })
  const append = (chunk) => {
    fontJob.log = (fontJob.log + String(chunk)).slice(-4000)
  }
  child.stdout.on('data', append)
  child.stderr.on('data', append)
  child.on('error', (error) => {
    fontJob = { ...fontJob, status: 'failed', finishedAt: Date.now(), error: String(error?.message || error) }
  })
  child.on('close', async (code) => {
    if (fontJob.status !== 'running') return
    if (code !== 0) {
      fontJob = { ...fontJob, status: 'failed', finishedAt: Date.now(), error: `font-catalog exited ${code}` }
      return
    }
    try {
      fontJob = { ...fontJob, status: 'reviewing' }
      const state = await runFontPipeline({ ctx, exe, directory, limit })
      fontJob = { ...fontJob, status: 'done', finishedAt: Date.now(), error: '', reviewed: state.reviewed, total: state.total }
    } catch (error) {
      fontJob = { ...fontJob, status: 'failed', finishedAt: Date.now(), error: String(error?.message || error) }
    }
  })
  return fontStatus(config)
}

function startSourceBridge(ctx, config) {
  const server = http.createServer(async (request, response) => {
    response.setHeader('Access-Control-Allow-Origin', '*')
    response.setHeader('Access-Control-Allow-Methods', 'GET, POST, OPTIONS')
    response.setHeader('Access-Control-Allow-Headers', 'Content-Type')
    response.setHeader('Cache-Control', 'no-store')
    response.setHeader('Content-Type', 'application/json; charset=utf-8')
    if (request.method === 'OPTIONS') {
      response.statusCode = 204
      response.end()
      return
    }
    try {
      if (request.method === 'GET' && request.url === '/sources') {
        response.end(JSON.stringify(await sourceSnapshot(config)))
        return
      }
      if (request.method === 'GET' && request.url === '/control-plane/status') {
        response.end(JSON.stringify(await fetchControlPlaneStatus(config)))
        return
      }
      if (request.method === 'POST' && request.url === '/control-plane/push') {
        const chunks = []
        for await (const chunk of request) chunks.push(chunk)
        const body = Buffer.concat(chunks).toString('utf8')
        response.end(JSON.stringify(await pushSettingsToControlPlane(config, body)))
        return
      }
      if (request.method === 'POST' && request.url === '/control-plane/pull') {
        response.end(JSON.stringify(await pullSettingsFromControlPlane(config)))
        return
      }
      if (request.method === 'POST' && request.url?.startsWith('/control-plane/ensure')) {
        const openStudio = new URL(request.url, 'http://localhost').searchParams.get('open') === '1'
        response.end(JSON.stringify(await ensureControlPlane(config, { openStudio })))
        return
      }
      if (request.method === 'POST' && request.url === '/control-plane/stop') {
        response.end(JSON.stringify(stopControlPlane()))
        return
      }
      if (request.method === 'GET' && request.url === '/fonts/status') {
        response.end(JSON.stringify(fontStatus(config)))
        return
      }
      if (request.method === 'POST' && request.url?.startsWith('/fonts/build')) {
        const limitParam = new URL(request.url, 'http://localhost').searchParams.get('limit')
        const limit = limitParam ? Number(limitParam) : undefined
        response.end(JSON.stringify(startFontBuild(ctx, config, limit)))
        return
      }
      if (request.url?.startsWith('/recording/')) {
        const chunks = []
        for await (const chunk of request) chunks.push(chunk)
        const body = Buffer.concat(chunks).toString('utf8')
        const result = await proxyRecorder(config, request.url, request.method, body)
        response.end(JSON.stringify(result))
        return
      }
      response.statusCode = 404
      response.end(JSON.stringify({ ok: false, error: 'not found' }))
    } catch (error) {
      response.statusCode = 500
      response.end(JSON.stringify({ ok: false, error: String(error?.message || error) }))
    }
  })
  server.on('error', (error) => {
    console.error('UDE settings source bridge unavailable', error?.message || error)
  })
  server.listen(BRIDGE_PORT, BRIDGE_HOST)
  return () => server.close()
}

export function apply(ctx, config) {
  writeSettingsSnapshot(config)
  ctx.effect(() => startSourceBridge(ctx, config), 'ude-settings: source bridge')
  ctx.inject(['settings'], (child) => {
    child.effect(() => child.settings.configure({ auto: false }, ctx.fiber))
  })
}
