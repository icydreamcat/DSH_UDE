import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'

import { apply } from './plan-guard.mjs'

function makeContext() {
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
  apply(ctx, { minMutationsBetweenPreviews: 3, maxPreviews: 8, maxFullPreviews: 3 })
  return (name, args = {}) => guard({ name, arguments: args, agent: { id: 'test-agent' } })
}

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ude-guard-'))
const planPath = path.join(dir, 'plan.json')
process.env.UDE_PLAN_PATH = planPath
const call = makeContext()

const missing = call('mcp__ude__doc_create', { width: 10, height: 10 })
assert.match(missing, /UDE_PLAN_REQUIRED/)

fs.writeFileSync(planPath, JSON.stringify({
  status: 'locked',
  canvas: { width: 800, height: 600 },
  layers: ['background', 'title'],
  checkpoints: ['structure', 'detail'],
  acceptance: ['one focal point'],
}))
assert.equal(call('mcp__ude__doc_create', { width: 800, height: 600 }), undefined)
assert.match(call('mcp__ude__render_preview', { scale: 0.4 }), /UDE_BATCH_REQUIRED/)
assert.equal(call('mcp__ude__text_add', { id: 'title' }), undefined)
assert.equal(call('mcp__ude__text_add', { id: 'caption' }), undefined)
assert.equal(call('mcp__ude__render_preview', { scale: 0.4 }), undefined)
assert.equal(call('mcp__ude__render_preview', { scale: 1 }), undefined)
assert.equal(call('mcp__ude__render_preview', { scale: 1 }), undefined)
assert.equal(call('mcp__ude__render_preview', { scale: 1 }), undefined)
assert.match(call('mcp__ude__render_preview', { scale: 1 }), /UDE_FULL_RES_BUDGET/)

fs.writeFileSync(planPath, JSON.stringify({ status: 'draft' }))
assert.match(call('mcp__ude__layer_add', {}), /UDE_PLAN_NOT_LOCKED/)

// Format/shot plan shape (the current design-verb plan) and design mutations.
fs.writeFileSync(planPath, JSON.stringify({
  status: 'locked',
  format: { width: 800, height: 600, frames: 1, fps: '30/1' },
  shots: [{ id: 'shot-1', start_frame: 0, end_frame: 1 }],
  checkpoints: ['structure'],
  acceptance: ['one focal point'],
}))
assert.equal(call('mcp__ude__design_apply', { plan: {} }), undefined)
assert.equal(call('mcp__ude__shot_compose', { shot: {} }), undefined)
assert.equal(call('mcp__ude__project_checkout', { path: 'x.udep' }), undefined)
assert.equal(call('mcp__ude__project_save', { path: 'x.udep' }), undefined)

fs.rmSync(dir, { recursive: true, force: true })
console.log('plan-guard tests OK')
