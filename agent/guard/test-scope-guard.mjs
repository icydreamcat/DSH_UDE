import assert from 'node:assert/strict'

import { apply } from './scope-guard.mjs'

function makeGuard(config = {}) {
  let guard
  const ctx = {
    tools: {
      guard(fn) {
        guard = fn
        return () => {}
      },
    },
    systemPrompt: {
      getSectionOrder: () => 0,
      section: () => () => {},
    },
    effect(fn) {
      fn()
      return () => {}
    },
  }
  apply(ctx, config)
  return (name, args = {}, agentId = 'agent-1') =>
    guard({ name, arguments: args, agent: { id: agentId } })
}

// 1. block-designer
{
  const call = makeGuard({ role: 'block-designer', scopeId: 'block-header' })
  assert.match(call('pwsh', { command: 'ls' }), /UDE_ROLE_DENIED/)
  assert.match(call('bash', { command: 'ls' }), /UDE_ROLE_DENIED/)
  assert.match(call('terminal_run', {}), /UDE_ROLE_DENIED/)
  assert.match(call('shell_exec', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__layer_add', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__render_preview', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__render_export', {}), /UDE_ROLE_DENIED/)
  assert.equal(call('mcp__ude__doc_inspect', {}), undefined)
  // Sibling isolation
  assert.equal(call('read_file', { path: 'output/blocks/block-header/spec.json' }), undefined)
  assert.equal(call('write_file', { path: 'output/blocks/block-header/layout.json' }), undefined)
  assert.match(call('read_file', { path: 'output/blocks/block-footer/spec.json' }), /UDE_SCOPE_VIOLATION/)
  assert.match(call('write_file', { path: 'output/blocks/block-hero/layout.json' }), /UDE_SCOPE_VIOLATION/)
}

// 2. block-executor
{
  const call = makeGuard({ role: 'block-executor', scopeId: 'block-hero', maxLayersPerBlock: 5 })
  assert.match(call('pwsh', { command: 'echo hi' }), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__doc_create', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__render_export', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__project_save', {}), /UDE_ROLE_DENIED/)
  assert.equal(call('mcp__ude__render_preview', {}), undefined)
  // Layer budget: 1 + 1 + 2 (engine_batch ops) + 1 (engine_batch layers) = 5 -> allowed
  assert.equal(call('mcp__ude__layer_add', {}), undefined)
  assert.equal(call('mcp__ude__text_add', {}), undefined)
  assert.equal(call('mcp__ude__engine_batch', {
    ops: [{ op: 'ellipse_add' }, { op: 'image_add' }, { op: 'transform_set' }],
  }), undefined)
  assert.equal(call('mcp__ude__engine_batch', { layers: [{ id: 'v1' }] }), undefined)
  // Exceeds cap (5 + 1 > 5)
  assert.match(call('mcp__ude__video_add', {}), /UDE_LAYER_CAP_EXCEEDED/)
  assert.match(call('mcp__ude__group_add', {}), /UDE_LAYER_CAP_EXCEEDED/)
  // Batch exceeding cap should fail cleanly
  const call2 = makeGuard({ role: 'block-executor', scopeId: 'block-card', maxLayersPerBlock: 3 })
  assert.equal(call2('mcp__ude__engine_batch', { layers: [1, 2] }), undefined)
  assert.match(call2('mcp__ude__engine_batch', { layers: [3, 4] }), /UDE_LAYER_CAP_EXCEEDED/)
  // Still has 1 slot left since rejected batch did not increment
  assert.equal(call2('mcp__ude__layer_add', {}), undefined)
}

// 3. lead
{
  const call = makeGuard({ role: 'lead' })
  assert.match(call('mcp__ude__layer_add', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__doc_create', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__engine_batch', { ops: [] }), /UDE_ROLE_DENIED/)
  assert.match(call('pwsh', { command: 'rm' }), /UDE_ROLE_DENIED/)
  assert.equal(call('mcp__ude__render_preview', {}), undefined)
  assert.equal(call('mcp__ude__doc_inspect', {}), undefined)
  assert.equal(call('read_file', { path: 'output/plan.json' }), undefined)
}

// 4. reviewer
{
  const call = makeGuard({ role: 'reviewer' })
  assert.match(call('mcp__ude__text_add', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__transform_set', {}), /UDE_ROLE_DENIED/)
  assert.match(call('bash', { command: 'touch x' }), /UDE_ROLE_DENIED/)
  assert.equal(call('mcp__ude__render_preview', {}), undefined)
  assert.equal(call('mcp__ude__doc_inspect', {}), undefined)
  assert.equal(call('read_file', { path: 'output/preview.png' }), undefined)
}

// 5. specialist
{
  const call = makeGuard({ role: 'specialist' })
  assert.match(call('pwsh', { command: 'ls' }), /UDE_ROLE_DENIED/)
  assert.match(call('bash', { command: 'ls' }), /UDE_ROLE_DENIED/)
  assert.match(call('terminal_run', {}), /UDE_ROLE_DENIED/)
  assert.match(call('exec', {}), /UDE_ROLE_DENIED/)
  assert.match(call('shell_exec', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__layer_add', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__render_export', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__render_preview', {}), /UDE_ROLE_DENIED/)
  assert.equal(call('mcp__ude__coord_inbox', {}), undefined)
  assert.equal(call('mcp__ude__coord_receipt', {}), undefined)
  assert.equal(call('mcp__ude__skill_read', {}), undefined)
  assert.equal(call('mcp__ude__skill_search', {}), undefined)
  assert.equal(call('mcp__ude__font_catalog_lookup', {}), undefined)
  assert.equal(call('mcp__ude__doc_get', {}), undefined)
}

// 6. pm
{
  const call = makeGuard({ role: 'pm' })
  assert.match(call('mcp__ude__layer_add', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__render_preview', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__render_export', {}), /UDE_ROLE_DENIED/)
  assert.match(call('mcp__ude__doc_create', {}), /UDE_ROLE_DENIED/)
  assert.equal(call('mcp__ude__doc_inspect', {}), undefined)
  assert.equal(call('read_file', { path: 'output/status.json' }), undefined)
}

console.log('scope-guard tests OK')
