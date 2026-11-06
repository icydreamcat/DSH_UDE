/**
 * UDE plan guard.
 *
 * Host-plane, monotonic guard over the UDE MCP tools only. It enforces:
 *   1. a locked plan file before any document mutation/render;
 *   2. a minimum batch size before a preview;
 *   3. preview/full-resolution render budgets per agent session.
 *
 * It never rewrites a tool call and never provides a Service. Tool names are
 * matched after the `mcp__ude__` prefix so other MCP servers are unaffected.
 */

import fs from 'node:fs'
import path from 'node:path'

export const inject = ['tools', 'systemPrompt']

const PREFIX = 'mcp__ude__'

const MUTATIONS = new Set([
  'doc_create',
  'doc_load',
  'layer_add',
  'layer_update',
  'layer_delete',
  'layer_reorder',
  'layer_duplicate',
  'group_add',
  'group_ungroup',
  'precomp_add',
  'precomp_ungroup',
  'ellipse_add',
  'image_add',
  'video_add',
  'text_add',
  'effect_add',
  'effect_update',
  'effect_remove',
  'effect_reorder',
  'filter_add',
  'filter_update',
  'filter_remove',
  'filter_reorder',
  'mask_set',
  'transform_set',
  'layer_timing_set',
  'audio_set',
  'audio_clear',
  'audio_add',
  'audio_update',
  'audio_remove',
  'timeline_set_duration',
  'keyframe_set',
  'keyframe_remove',
  'design_apply',
  'shot_compose',
  'project_checkout',
  'project_save',
  'project_shot_patch',
  'project_shot_add',
  'project_shot_remove',
  'project_shot_reorder',
  'project_meta_patch',
])

const RENDER_TOOLS = new Set(['render_preview', 'render_export', 'proxy_export', 'project_preview'])

function planCandidates(config) {
  const candidates = []
  if (config && typeof config.planPath === 'string' && config.planPath.trim()) {
    candidates.push(config.planPath.trim())
  }
  if (process.env.UDE_PLAN_PATH) candidates.push(process.env.UDE_PLAN_PATH)
  if (process.env.DSH_PROFILE_DIR) {
    candidates.push(path.join(process.env.DSH_PROFILE_DIR, 'ude-plan.json'))
  }
  if (process.env.UDE_WORKSPACE) {
    candidates.push(path.join(process.env.UDE_WORKSPACE, 'plan.json'))
  }
  candidates.push(path.join(process.cwd(), 'output', 'plan.json'))
  candidates.push(path.join(process.cwd(), 'plan.json'))
  // Workspace layouts where the Harness was started from a sibling directory.
  const parent = path.dirname(process.cwd())
  candidates.unshift(path.join(parent, 'DSH_UDE', 'output', 'plan.json'))
  candidates.push(path.join(process.cwd(), '..', 'DSH_UDE', 'output', 'plan.json'))
  return [...new Set(candidates)]
}

function findPlan(config) {
  for (const candidate of planCandidates(config)) {
    try {
      if (!fs.existsSync(candidate)) continue
      const data = JSON.parse(fs.readFileSync(candidate, 'utf8'))
      return { path: candidate, data, error: '' }
    } catch (error) {
      return { path: candidate, data: null, error: String(error.message || error) }
    }
  }
  return {
    path: planCandidates(config)[0] || path.join(process.cwd(), 'output', 'plan.json'),
    data: null,
    error: 'plan.json not found',
  }
}

function planError(found) {
  if (found.data && found.data.status !== 'locked') {
    return `UDE_PLAN_NOT_LOCKED: set "status":"locked" in ${found.path} before mutating.`
  }
  if (found.data) {
    const data = found.data
    const missing = []
    const format = data.format || data.canvas
    if (!format || !(Number(format.width) > 0) || !(Number(format.height) > 0)) missing.push('format/canvas')
    const hasShots = Array.isArray(data.shots) && data.shots.length > 0
    const hasLayers = Array.isArray(data.layers) && data.layers.length > 0
    if (!hasShots && !hasLayers) missing.push('shots/layers')
    if (!Array.isArray(data.checkpoints) || data.checkpoints.length === 0) missing.push('checkpoints')
    if (!Array.isArray(data.acceptance) || data.acceptance.length === 0) missing.push('acceptance')
    if (missing.length) return `UDE_PLAN_INCOMPLETE: missing ${missing.join(', ')} in ${found.path}.`
    return ''
  }
  return `UDE_PLAN_REQUIRED: create a locked plan at ${found.path} (${found.error}) before mutating or rendering.`
}

function scaleOf(args) {
  const value = args && typeof args === 'object' ? Number(args.scale) : 1
  return Number.isFinite(value) && value > 0 ? value : 1
}

function toolName(execution) {
  const name = String(execution && execution.name ? execution.name : '')
  return name.startsWith(PREFIX) ? name.slice(PREFIX.length) : ''
}

export function apply(ctx, config = {}) {
  const minBatch = Math.max(0, Number(config.minMutationsBetweenPreviews ?? 3))
  const maxPreviews = Math.max(1, Number(config.maxPreviews ?? 8))
  const maxFullPreviews = Math.max(1, Number(config.maxFullPreviews ?? 3))
  const state = new Map()

  const stateFor = (execution) => {
    const key = execution && execution.agent && execution.agent.id ? String(execution.agent.id) : 'global'
    if (!state.has(key)) {
      state.set(key, { pending: 0, previews: 0, fullPreviews: 0 })
    }
    return state.get(key)
  }

  const personaOrder = ctx.systemPrompt.getSectionOrder('DEPLOYMENT_PERSONA_PREFIX')
  ctx.effect(
    () =>
      ctx.systemPrompt.section({
        name: 'ude:integrity',
        order: Number.isFinite(personaOrder) ? personaOrder + 100 : 900,
        text: [
          'When using mcp__ude__* tools, be truthful about what actually ran.',
          'Never claim a render, measurement, file, URL or parameter unless the tool result provides it.',
          'Do not invent or tune parameters to pass validation; report the failure instead.',
          'A green validation report only means measured fields are in range. Inspect the whole frame first; a measured pass on the wrong structure is a failure.',
          'Do not publish skills or claim human approval on a human behalf.',
        ].join('\n'),
      }),
    'ude-plan-guard.integrity',
  )

  ctx.effect(
    () =>
      ctx.systemPrompt.section({
        name: 'ude:plan-guard',
        order: Number.isFinite(personaOrder) ? personaOrder + 101 : 901,
        text: [
          'When using mcp__ude__* tools: a locked plan (default $DSH_PROFILE_DIR/ude-plan.json) is required before any document mutation.',
          'Plan the structure first, batch mutations, and do not render after every edit.',
          'The first preview is a low-resolution structural checkpoint; full-resolution previews and final export are budgeted.',
          'A green validation report never proves the output is the requested object; inspect the whole frame first.',
          'A denial from the UDE plan guard is a blocker; do not bypass it or invent a result.',
        ].join('\n'),
      }),
    'ude-plan-guard.systemPrompt',
  )

  ctx.effect(
    () =>
      ctx.tools.guard((execution) => {
        const name = toolName(execution)
        if (!name || (!MUTATIONS.has(name) && !RENDER_TOOLS.has(name))) return undefined

        const found = findPlan(config)
        if (!found.data) return planError(found)
        if (found.data.status !== 'locked') return planError(found)
        const incomplete = planError(found)
        if (incomplete) return incomplete

        const current = stateFor(execution)
        if (MUTATIONS.has(name)) {
          current.pending += 1
          return undefined
        }

        if (name === 'render_preview') {
          if (current.previews >= maxPreviews) {
            return `UDE_RENDER_BUDGET: preview budget ${maxPreviews} exhausted; change the plan or export final once.`
          }
          if (current.pending > 0 && current.pending < minBatch) {
            return `UDE_BATCH_REQUIRED: only ${current.pending} mutation(s) since last render; batch at least ${minBatch} before a preview.`
          }
          current.previews += 1
          current.pending = 0
          if (scaleOf(execution.arguments) >= 0.75) {
            current.fullPreviews += 1
            if (current.fullPreviews > maxFullPreviews) {
              return `UDE_FULL_RES_BUDGET: full-resolution preview budget ${maxFullPreviews} exhausted.`
            }
          }
          return undefined
        }

        // render_export / proxy_export are final-output operations, not a free
        // preview channel. Keep them behind the plan and the preview budget.
        if (current.previews === 0) {
          return 'UDE_CHECKPOINT_REQUIRED: render a low-resolution structural preview before final export.'
        }
        return undefined
      }),
    'ude-plan-guard.tools.guard',
  )
}
