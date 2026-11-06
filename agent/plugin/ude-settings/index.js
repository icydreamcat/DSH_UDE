import http from 'node:http'
import { execFile } from 'node:child_process'
import { existsSync } from 'node:fs'
import { promisify } from 'node:util'
import z from '@deepseek-ai/schemastery'

const execFileAsync = promisify(execFile)
const BRIDGE_PORT = 43117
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
  designMode: z.string().default('rules').description('Default orchestration mode').volatile(),
  planLock: z.boolean().default(true).description('Require an accepted manifest before live-document writes').volatile(),
  cpuCores: z.number().min(1).max(64).default(8).description('CPU worker pool size').volatile(),
  gpuMode: z.string().default('auto').description('auto, discrete or integrated').volatile(),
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

function workspacePath(config) {
  return readConfig(config, 'workspace') || process.env.UDE_WORKSPACE || process.cwd()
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

function startSourceBridge(config) {
  const server = http.createServer(async (request, response) => {
    response.setHeader('Access-Control-Allow-Origin', '*')
    response.setHeader('Cache-Control', 'no-store')
    response.setHeader('Content-Type', 'application/json; charset=utf-8')
    if (request.method !== 'GET' || request.url !== '/sources') {
      response.statusCode = 404
      response.end(JSON.stringify({ ok: false, error: 'not found' }))
      return
    }
    try {
      response.end(JSON.stringify(await sourceSnapshot(config)))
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
  ctx.effect(() => startSourceBridge(config), 'ude-settings: source bridge')
  ctx.inject(['settings'], (child) => {
    child.effect(() => child.settings.configure({ auto: false }, ctx.fiber))
  })
}
