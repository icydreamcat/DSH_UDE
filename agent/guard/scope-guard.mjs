/**
 * UDE role/scope guard.
 *
 * Host-plane, preset-scoped guard enforcing Water-Life role boundaries:
 *   - block-designer: no shell, no mcp__ude__* write/render, no sibling block-* fs access
 *   - block-executor: no shell, no doc_create/render_export/project_save, enforces maxLayersPerBlock
 *   - lead: no mcp__ude__* live-document writes, no shell mutations
 *   - reviewer: no mcp__ude__* mutations, no shell writes
 *   - specialist: no shell, no mcp__ude__* authoring/mutation/render tools
 *   - pm: no mcp__ude__* authoring/render tools
 *
 * Exports `inject = ['tools', 'systemPrompt']` and `apply(ctx, config = {})`.
 */

export const inject = ['tools', 'systemPrompt']

const UDE_PREFIX = 'mcp__ude__'
const SHELL_PATTERN = /(pwsh|bash|terminal|exec|shell)/i
const FS_TOOL_PATTERN = /(^fs[_.:]|^tool[_-]?fs|^mcp__fs__|\b(read|write|edit|delete|remove|list|glob|grep|stat|copy|move)(_?file|_?dir)?\b)/i
const BLOCK_ID_PATTERN = /\b(block-[A-Za-z0-9_-]+)\b/g

const LAYER_ADD_TOOLS = new Set([
  'layer_add',
  'ellipse_add',
  'text_add',
  'image_add',
  'video_add',
  'group_add',
])

const EXECUTOR_FORBIDDEN = new Set([
  'doc_create',
  'render_export',
  'project_save',
])

const WRITE_TOOLS = new Set([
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
  'engine_batch',
  'project_checkout',
  'project_save',
  'project_shot_patch',
  'project_shot_add',
  'project_shot_remove',
  'project_shot_reorder',
  'project_meta_patch',
])

const RENDER_TOOLS = new Set([
  'render_preview',
  'render_export',
  'proxy_export',
  'project_preview',
])

function udeToolName(execution) {
  const name = String(execution?.name || '')
  return name.startsWith(UDE_PREFIX) ? name.slice(UDE_PREFIX.length) : ''
}

function isShellTool(name) {
  return SHELL_PATTERN.test(String(name || ''))
}

function isFsTool(name) {
  return FS_TOOL_PATTERN.test(String(name || ''))
}

function collectStrings(value, out = []) {
  if (typeof value === 'string') {
    out.push(value)
    return out
  }
  if (Array.isArray(value)) {
    for (const item of value) collectStrings(item, out)
    return out
  }
  if (value && typeof value === 'object') {
    for (const val of Object.values(value)) collectStrings(val, out)
  }
  return out
}

function findSiblingBlock(args, scopeId) {
  if (!scopeId) return ''
  const strings = collectStrings(args)
  for (const text of strings) {
    BLOCK_ID_PATTERN.lastIndex = 0
    let match
    while ((match = BLOCK_ID_PATTERN.exec(text)) !== null) {
      if (match[1] !== scopeId) return match[1]
    }
  }
  return ''
}

function countAddedLayers(name, args) {
  if (LAYER_ADD_TOOLS.has(name)) return 1
  if (name === 'engine_batch' && args && typeof args === 'object') {
    if (Array.isArray(args.ops)) {
      return args.ops.filter((op) => {
        const kind = String(op?.op || op?.tool || op?.name || op?.type || '').replace(UDE_PREFIX, '')
        if (!kind) return true
        return LAYER_ADD_TOOLS.has(kind)
      }).length
    }
    if (Array.isArray(args.layers)) return args.layers.length
  }
  return 0
}

export function apply(ctx, config = {}) {
  const role = String(config.role || process.env.UDE_ROLE || '').trim().toLowerCase()
  const scopeId = String(config.scopeId || process.env.UDE_BLOCK_ID || '').trim()
  const maxLayersPerBlock = Math.max(1, Number(config.maxLayersPerBlock ?? 65))
  const layerCounts = new Map()

  const stateFor = (execution) => {
    const key = execution?.agent?.id ? String(execution.agent.id) : (scopeId || 'global')
    if (!layerCounts.has(key)) layerCounts.set(key, { layers: 0 })
    return layerCounts.get(key)
  }

  const personaOrder = ctx.systemPrompt?.getSectionOrder?.('DEPLOYMENT_PERSONA_PREFIX')
  if (ctx.systemPrompt?.section) {
    ctx.effect(
      () =>
        ctx.systemPrompt.section({
          name: 'ude:scope-guard',
          order: Number.isFinite(personaOrder) ? personaOrder + 102 : 902,
          text: [
            `Active UDE role: ${role || 'unspecified'}${scopeId ? ` (scope: ${scopeId})` : ''}.`,
            `Max layers per block: ${maxLayersPerBlock}.`,
            ...(role === 'specialist'
              ? ['Specialist contract: advisory/coordination role only; shell/terminal tools and mcp__ude__* authoring, mutation, or render tools are denied.']
              : []),
            'Scope guard denials are hard role boundaries; report the denial instead of attempting workarounds.',
          ].join('\n'),
        }),
      'ude-scope-guard.systemPrompt',
    )
  }

  ctx.effect(
    () =>
      ctx.tools.guard((execution) => {
        const rawName = String(execution?.name || '')
        const udeName = udeToolName(execution)
        const args = execution?.arguments || {}

        if (role === 'block-designer') {
          if (isShellTool(rawName)) {
            return `UDE_ROLE_DENIED: role "block-designer" cannot invoke shell/terminal tool "${rawName}".`
          }
          if (udeName && (WRITE_TOOLS.has(udeName) || RENDER_TOOLS.has(udeName))) {
            return `UDE_ROLE_DENIED: role "block-designer" cannot call mcp__ude__${udeName}.`
          }
          if (isFsTool(rawName)) {
            const sibling = findSiblingBlock(args, scopeId)
            if (sibling) {
              return `UDE_SCOPE_VIOLATION: role "block-designer" scoped to "${scopeId}" cannot access sibling "${sibling}".`
            }
          }
          return undefined
        }

        if (role === 'block-executor') {
          if (isShellTool(rawName)) {
            return `UDE_ROLE_DENIED: role "block-executor" cannot invoke shell/terminal tool "${rawName}".`
          }
          if (udeName && EXECUTOR_FORBIDDEN.has(udeName)) {
            return `UDE_ROLE_DENIED: role "block-executor" cannot call mcp__ude__${udeName}.`
          }
          if (udeName) {
            const delta = countAddedLayers(udeName, args)
            if (delta > 0) {
              const state = stateFor(execution)
              if (state.layers + delta > maxLayersPerBlock) {
                return `UDE_LAYER_CAP_EXCEEDED: adding ${delta} layer(s) would reach ${state.layers + delta}, exceeding maxLayersPerBlock (${maxLayersPerBlock}).`
              }
              state.layers += delta
            }
          }
          return undefined
        }

        if (role === 'lead') {
          if (isShellTool(rawName)) {
            return `UDE_ROLE_DENIED: role "lead" cannot invoke shell mutation tool "${rawName}".`
          }
          if (udeName && WRITE_TOOLS.has(udeName)) {
            return `UDE_ROLE_DENIED: role "lead" cannot mutate live document with mcp__ude__${udeName}.`
          }
          return undefined
        }

        if (role === 'reviewer') {
          if (isShellTool(rawName)) {
            return `UDE_ROLE_DENIED: role "reviewer" cannot invoke shell write tool "${rawName}".`
          }
          if (udeName && WRITE_TOOLS.has(udeName)) {
            return `UDE_ROLE_DENIED: role "reviewer" cannot mutate document with mcp__ude__${udeName}.`
          }
          return undefined
        }

        if (role === 'specialist') {
          if (isShellTool(rawName)) {
            return `UDE_ROLE_DENIED: role "specialist" cannot invoke shell/terminal tool "${rawName}".`
          }
          if (udeName && (WRITE_TOOLS.has(udeName) || RENDER_TOOLS.has(udeName))) {
            return `UDE_ROLE_DENIED: role "specialist" cannot invoke authoring/mutation/render tool mcp__ude__${udeName}.`
          }
          return undefined
        }

        if (role === 'pm') {
          if (udeName && (WRITE_TOOLS.has(udeName) || RENDER_TOOLS.has(udeName))) {
            return `UDE_ROLE_DENIED: role "pm" cannot invoke authoring/render tool mcp__ude__${udeName}.`
          }
          return undefined
        }

        return undefined
      }),
    'ude-scope-guard.tools.guard',
  )
}
