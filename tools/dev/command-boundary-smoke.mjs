#!/usr/bin/env node
// End-to-end command-boundary smoke: real stdio MCP, no unit-test shortcuts.
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { mkdir } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '..', '..');
const bin = process.env.UDE_BIN ?? join(repo, '..', 'tools', 'bin', 'ude.exe');
const workspace = process.env.UDE_WORKSPACE ?? resolve(repo, '..', 'output');
const protocol = '2026-07-28';
const meta = {
  'io.modelcontextprotocol/protocolVersion': protocol,
  'io.modelcontextprotocol/clientInfo': { name: 'command-boundary-smoke', version: '1.0.0' },
  'io.modelcontextprotocol/clientCapabilities': {},
};
await mkdir(workspace, { recursive: true });
const child = spawn(bin, ['mcp', '--stdio'], {
  cwd: repo, env: { ...process.env, UDE_WORKSPACE: workspace }, stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true,
});
child.stderr.on('data', (chunk) => process.stderr.write(`[ude] ${chunk}`));
const pending = new Map(); let nextId = 1; let closed = false;
createInterface({ input: child.stdout }).on('line', (line) => {
  if (!line.trim()) return;
  const msg = JSON.parse(line); if (msg.id === undefined) return;
  const w = pending.get(msg.id); if (!w) return;
  pending.delete(msg.id); clearTimeout(w.timer);
  if (msg.error) w.reject(new Error(`${msg.error.code}: ${msg.error.message}`)); else w.resolve(msg.result);
});
child.on('close', (code) => { closed = true; for (const w of pending.values()) { clearTimeout(w.timer); w.reject(new Error(`engine exited ${code}`)); } pending.clear(); });
function send(method, params = {}) {
  const id = nextId++;
  child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`);
  return new Promise((res, rej) => {
    const timer = setTimeout(() => { pending.delete(id); rej(new Error(`${method} timeout`)); }, 60000);
    pending.set(id, { resolve: res, reject: rej, timer });
  });
}
function textJson(result, name = "tool") {
  const text = (result.content ?? []).find((i) => i.type === 'text')?.text;
  if (text === undefined) throw new Error(`${name}: no text`);
  try { return JSON.parse(text); } catch { throw new Error(`${name}: ${text}`); }
}
async function call(name, args = {}) {
  const result = await send('tools/call', { name, arguments: args, _meta: meta });
  const value = textJson(result, name);
  if (value.ok === false) throw new Error(`${name}: ${JSON.stringify(value)}`);
  return value;
}
let passed = 0;
function check(condition, message) { if (!condition) throw new Error(message); passed += 1; }

try {
  await send('server/discover', { _meta: meta });
  const tools = await send('tools/list', { _meta: meta });
  check(Array.isArray(tools.tools) && tools.tools.length === 112, `tools ${tools.tools?.length}`);
  await call('design_mode', { mode: 'tool' });
  await call('doc_create', { width: 256, height: 256, background: '#101010' });

  const a = await call('layer_add', { x: 10, y: 10, w: 80, h: 60, fill: '#FF0000' });
  const b = await call('layer_add', { x: 100, y: 20, w: 50, h: 50, fill: '#00FF00' });
  check(a.layer && b.layer && a.layer.id !== b.layer.id, 'layer ids');
  const updated = await call('layer_update', { layer_id: a.layer.id, opacity: 0.7, fill: '#FF8800' });
  check(Math.abs(updated.layer.opacity - 0.7) < 0.001, 'layer_update opacity');
  const transformed = await call('transform_set', { layer_id: a.layer.id, rotation: 15, scale_x: 1.2 });
  check(Math.abs(transformed.layer.transform.rotation - 15) < 0.001, 'transform');
  const dup = await call('layer_duplicate', { layer_id: a.layer.id, new_id: 'copy-a' });
  check(dup.layer.id === 'copy-a', 'duplicate id');
  const reordered = await call('layer_reorder', { layer_id: 'copy-a', index: 0 });
  check(reordered.layerIds[0] === 'copy-a', 'reorder');
  await call('layer_delete', { layer_id: 'copy-a' });

  const fx = await call('effect_add', { layer_id: a.layer.id, type: 'dropShadow', color: '#00000080', distance: 4, size: 8 });
  check(fx.effectCount === 1 && fx.layer.effects.length === 1, 'effect add');
  const fxId = fx.layer.effects[0].id;
  const fxu = await call('effect_update', { layer_id: a.layer.id, effect_id: fxId, patch: { size: 12 } });
  check(Math.abs(fxu.effect.effect.size - 12) < 0.001, 'effect update');
  const fl = await call('filter_add', { type: 'blur', radius: 1.5 });
  check(fl.filterCount === 1, 'filter add');
  const flId = fl.filters[0].id;
  const flu = await call('filter_update', { filter_id: flId, patch: { radius: 2.5 } });
  check(Math.abs(flu.filter.filter.radius - 2.5) < 0.001, 'filter update');

  const grouped = await call('group_add', { layer_ids: [a.layer.id, b.layer.id], id: 'g1', name: 'G' });
  check(grouped.group.id === 'g1' && grouped.group.children.length === 2, 'group');
  const pre = await call('precomp_add', { group_id: 'g1' });
  check(pre.precompCount >= 1 && pre.layer.precomp_id, 'precomp');
  await call('audio_add', { id: 'a1', src: 'cache/none.wav' });
  await call('audio_update', { id: 'a1', volume: 0.5 });
  const audio = await call('audio_list');
  check(audio.audioTracks[0].volume === 0.5, 'audio update');
  await call('audio_remove', { id: 'a1' });

  await call('timeline_set_duration', { frames: 60, fps: '30/1' });
  await call('keyframe_set', { layer_id: pre.layer.id, property: 'opacity', frame: 0, value: 1, easing: 'linear' });
  await call('keyframe_set', { layer_id: pre.layer.id, property: 'opacity', frame: 30, value: 0.2, easing: 'linear' });
  const keys = await call('keyframe_list', { layer_id: pre.layer.id });
  check(keys.tracks.length === 1, 'keyframe list');
  const save = await call('doc_save', { path: 'cache/command-boundary.json' });
  check(save.bytes > 0, 'doc save');
  const load = await call('doc_load', { path: 'cache/command-boundary.json' });
  check(load.layerCount >= 1, 'doc load');
  await call('layer_add', { x: 180, y: 180, w: 20, h: 20, fill: '#0000FF' });
  await call('undo');
  await call('redo');

  const scene = await call('scene3d_preview', {
    width: 64, height: 64, backend: 'cpu', path: 'cache/command-boundary-3d.png',
    scene: { camera: { position: [0, 0, 4], target: [0, 0, 0] },
      objects: [{ shape: 'sphere', position: [0, 0, 0], size: [1, 1, 1], color: '#ff4444' }],
      render: { mode: 'raster' } },
  });
  check(scene.backend === 'cpu' && scene.bytes > 0, 'scene3d');
  const render = await call('render_preview', { format: 'png', path: 'cache/command-boundary.png', scale: 1 });
  check(render.bytes > 0 && render.report.submit_count === 1, 'render');
  console.log(`command-boundary smoke OK: ${passed} checks, ${tools.tools.length} tools`);
} catch (error) {
  console.error(`command-boundary smoke FAILED: ${error.message}`);
  process.exitCode = 1;
} finally {
  child.stdin.end();
  if (!closed) await new Promise((res) => { const t = setTimeout(() => { child.kill(); res(); }, 5000); child.on('close', () => { clearTimeout(t); res(); }); });
}
