// Independent font-sheet reviewer: one lightweight Host LLM call per page.
// No Session, no chat history, no UDE MCP tool calls.
import { readFile, writeFile, mkdir, unlink } from 'node:fs/promises'
import { join } from 'node:path'
import { spawn } from 'node:child_process'

const SYSTEM = `You are UDE's font-sheet reviewer. You receive exactly one font sample page and its slot table.
Return only one JSON object: {"annotations":[...]}. No Markdown, no explanation, no tool calls.

Rules:
- Only judge what is visible in the image and the slot metadata.
- If cjk_coverage is false, never claim Chinese support.
- Use status="unverified" when uncertain; do not guess.
- usage values are limited to: title, subtitle, body, caption, ui, code, display, poster, long-text, print, screen.
- Keep family exactly as supplied.
Each annotation: index, family, serif (boolean|null), usage (array), personality (array of short tags), confidence (0..1), status ("annotated" or "unverified").`

function jsonText(text) {
  const fenced = text.match(/```(?:json)?\s*([\s\S]*?)```/i)
  const body = fenced ? fenced[1] : text
  const start = body.indexOf('{')
  const end = body.lastIndexOf('}')
  if (start < 0 || end <= start) throw new Error('font review returned no JSON object')
  try {
    return JSON.parse(body.slice(start, end + 1))
  } catch (error) {
    throw new Error(`font review JSON parse failed: ${error.message}; tail=${body.slice(Math.max(0, end - 300), end + 1)}`)
  }
}

async function callReviewer(ctx, imagePath, manifest) {
  const llm = ctx.get('llm')
  const attachments = ctx.get('attachments')
  const selection = ctx.get('agentDefaultModel')?.currentSelection?.()
  if (!llm || !attachments || !selection?.provider || !selection?.model) {
    throw new Error('font review requires Host llm, attachments and agentDefaultModel services')
  }
  const model = await llm.resolveModelInfo(selection.provider, selection.model)
  if (model.inputModalities && !model.inputModalities.includes('image')) {
    throw new Error(`font review model ${selection.provider}/${selection.model} does not accept images`)
  }
  const image = await attachments.saveImage({ data: await readFile(imagePath), mediaType: 'image/png', name: `font-${manifest.page}.png` })
  const slotTable = manifest.slots.map((slot) => ({
    index: slot.index,
    family: slot.family,
    cjk_coverage: slot.cjk_coverage,
    latin_coverage: slot.latin_coverage,
  }))
  const prompt = [
    `PAGE ${manifest.page}`,
    `SLOTS ${JSON.stringify(slotTable)}`,
    'Return exactly one JSON object with an annotations array.',
  ].join('\n')
  const messages = [{
    role: 'user',
    content: [
      { type: 'image', attachment: image },
      { type: 'text', text: prompt },
    ],
  }]
  let text = ''
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(new Error('font review timed out after 120s')), 120000)
  try {
  for await (const chunk of llm.stream({
    provider: selection.provider,
    model: selection.model,
    system: SYSTEM,
    messages,
    maxTokens: 6000,
    temperature: 0.1,
    signal: controller.signal,
  })) {
    if (chunk.type === 'text-delta') text += chunk.text
    if (chunk.type === 'finish' && chunk.reason?.kind === 'error') {
      throw new Error(`font review model failed: ${chunk.reason.failure?.message || 'unknown'}`)
    }
    if (chunk.type === 'finish' && chunk.reason?.kind === 'aborted') {
      throw new Error('font review aborted')
    }
  }
  const parsed = jsonText(text)
  if (!Array.isArray(parsed.annotations)) throw new Error('font review JSON has no annotations[]')
  return parsed.annotations
  } finally {
    clearTimeout(timer)
  }
}

async function callReviewerWithRetry(ctx, imagePath, manifest, attempts = 5) {
  let last
  for (let attempt = 1; attempt <= attempts; attempt += 1) {
    try {
      return await callReviewer(ctx, imagePath, manifest)
    } catch (error) {
      last = error
      if (attempt < attempts) {
        const backoff = Math.min(30000, 2000 * 2 ** (attempt - 1)) + Math.floor(Math.random() * 1000)
        await new Promise((resolve) => setTimeout(resolve, backoff))
      }
    }
  }
  throw new Error(`page ${manifest.page} review failed after ${attempts} attempts: ${last?.message || last}`)
}

async function importAnnotations(exe, directory, annotations) {
  const unique = [...new Map(annotations.map((entry) => [entry.index, entry])).values()]
  const file = join(directory, `annotations-${process.pid}.json`)
  await writeFile(file, JSON.stringify({ annotations: unique }, null, 2), 'utf8')
  try {
    await new Promise((resolve, reject) => {
      const child = spawn(exe, ['font-catalog-import', '--file', file, '--output', directory], { windowsHide: true })
      let out = ''
      child.stdout.on('data', (chunk) => { out += String(chunk) })
      child.stderr.on('data', (chunk) => { out += String(chunk) })
      child.on('error', reject)
      child.on('close', (code) => {
        if (code === 0) resolve()
        else reject(new Error(`font-catalog-import exited ${code}: ${out.slice(-500)}`))
      })
    })
  } finally {
    await unlink(file).catch(() => {})
  }
}

export async function runFontPipeline({ ctx, exe, directory, limit }) {
  const inventory = JSON.parse(await readFile(join(directory, 'inventory.json'), 'utf8'))
  const pages = Array.isArray(inventory.catalog) ? inventory.catalog : []
  const total = limit ? Math.min(limit, pages.length) : pages.length
  const statePath = join(directory, 'pipeline.json')
  await mkdir(directory, { recursive: true })
  const state = { phase: 'reviewing', page: 0, reviewed: 0, total, updatedAt: Date.now() }
  await writeFile(statePath, JSON.stringify(state, null, 2))
  let all = []
  try {
    const catalogPath = join(directory, 'catalog-v1.json')
    try {
      const existing = JSON.parse(await readFile(catalogPath, 'utf8'))
      all = Array.isArray(existing.families) ? existing.families : []
    } catch { all = [] }
    for (let index = 0; index < total; index += 1) {
      const page = pages[index]
      const pageStem = `page-${String(page.page).padStart(3, '0')}`
      const cachePath = join(directory, `${pageStem}-annotations.json`)
      state.page = page.page
      state.reviewed = index
      state.updatedAt = Date.now()
      await writeFile(statePath, JSON.stringify(state, null, 2))
      let annotations
      try {
        annotations = JSON.parse(await readFile(cachePath, 'utf8'))
      } catch {
        const manifest = JSON.parse(await readFile(join(directory, `${pageStem}.json`), 'utf8'))
        annotations = await callReviewerWithRetry(ctx, join(directory, page.image.split(/[\\/]/).pop()), manifest)
        await writeFile(cachePath, JSON.stringify(annotations, null, 2))
      }
      all.push(...annotations)
      await importAnnotations(exe, directory, all)
      state.reviewed = index + 1
      state.updatedAt = Date.now()
      await writeFile(statePath, JSON.stringify(state, null, 2))
    }
  } catch (error) {
    state.phase = 'failed'
    state.error = String(error?.message || error)
    state.updatedAt = Date.now()
    await writeFile(statePath, JSON.stringify(state, null, 2))
    throw error
  }
  state.phase = 'catalog_ready'
  state.page = 0
  state.reviewed = total
  state.updatedAt = Date.now()
  await writeFile(statePath, JSON.stringify(state, null, 2))
  return state
}
