#!/usr/bin/env node
// R11-4d external integration smoke: no agent, no manifest.
// Starts ude mcp --stdio, negotiates 2026-07-28, switches to tool mode,
// creates a document, adds a layer, and reads ude://tool-manifest.

import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '..', '..');
const bin = process.env.UDE_BIN ?? join(repo, '..', 'tools', 'bin', 'ude.exe');
const workspace = process.env.UDE_WORKSPACE ?? resolve(repo, '..', 'output');
const protocol = '2026-07-28';
const meta = {
  'io.modelcontextprotocol/protocolVersion': protocol,
  'io.modelcontextprotocol/clientInfo': { name: 'tool-mode-smoke', version: '1.0.0' },
  'io.modelcontextprotocol/clientCapabilities': {},
};

const child = spawn(bin, ['mcp', '--stdio'], {
  cwd: repo,
  env: { ...process.env, UDE_WORKSPACE: workspace },
  stdio: ['pipe', 'pipe', 'pipe'],
  windowsHide: true,
});
child.stderr.on('data', (chunk) => process.stderr.write(`[ude] ${chunk}`));

const pending = new Map();
let nextId = 1;
let closed = false;
const lines = createInterface({ input: child.stdout });
lines.on('line', (line) => {
  if (line.trim() === '') return;
  const message = JSON.parse(line);
  if (message.id === undefined) return;
  const waiter = pending.get(message.id);
  if (waiter === undefined) return;
  pending.delete(message.id);
  clearTimeout(waiter.timer);
  if (message.error) waiter.reject(new Error(`${message.error.code}: ${message.error.message}`));
  else waiter.resolve(message.result);
});
child.on('close', (code) => {
  closed = true;
  for (const waiter of pending.values()) {
    clearTimeout(waiter.timer);
    waiter.reject(new Error(`engine exited (code ${code})`));
  }
  pending.clear();
});

function send(method, params = {}) {
  const id = nextId++;
  child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`);
  return new Promise((resolvePromise, rejectPromise) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      rejectPromise(new Error(`${method} timed out`));
    }, 60_000);
    pending.set(id, { resolve: resolvePromise, reject: rejectPromise, timer });
  });
}

function textJson(result) {
  const text = (result.content ?? []).find((item) => item.type === 'text')?.text;
  if (text === undefined) throw new Error('tool result has no text content');
  return JSON.parse(text);
}

try {
  const discover = await send('server/discover', { _meta: meta });
  if (!discover.supportedVersions.includes(protocol)) {
    throw new Error(`discover does not offer ${protocol}: ${JSON.stringify(discover.supportedVersions)}`);
  }
  const listed = await send('tools/list', { _meta: meta });
  if (!Array.isArray(listed.tools) || listed.tools.length < 100) {
    throw new Error(`unexpected tools/list: ${JSON.stringify(listed).slice(0, 200)}`);
  }
  const mode = textJson(await send('tools/call', {
    name: 'design_mode', arguments: { mode: 'tool' }, _meta: meta,
  }));
  if (mode.designMode !== 'tool' || mode.planLock !== false) {
    throw new Error(`tool mode was not direct: ${JSON.stringify(mode)}`);
  }
  const doc = textJson(await send('tools/call', {
    name: 'doc_create', arguments: { width: 32, height: 32, background: '#FFFFFF' }, _meta: meta,
  }));
  if (doc.ok !== true) throw new Error(`doc_create failed: ${JSON.stringify(doc)}`);
  const layer = textJson(await send('tools/call', {
    name: 'layer_add', arguments: { x: 0, y: 0, w: 8, h: 8, fill: '#FF0000' }, _meta: meta,
  }));
  if (layer.ok !== true) throw new Error(`layer_add failed: ${JSON.stringify(layer)}`);

  const manifestResource = await send('resources/read', { uri: 'ude://tool-manifest', _meta: meta });
  const manifestText = (manifestResource.contents ?? []).find((item) => item.uri === 'ude://tool-manifest')?.text;
  if (!manifestText) throw new Error('tool manifest resource missing');
  const manifest = JSON.parse(manifestText);
  if (manifest.mode !== 'tool' || manifest.modelDecisions !== false || manifest.writePolicy?.planLock !== false) {
    throw new Error(`bad tool manifest: ${JSON.stringify(manifest)}`);
  }

  console.log(`tool-mode smoke OK: ${listed.tools.length} tools, ${protocol}, no manifest, no agent`);
} catch (error) {
  console.error(`tool-mode smoke FAILED: ${error.message}`);
  process.exitCode = 1;
} finally {
  child.stdin.end();
  if (!closed) {
    await new Promise((resolvePromise) => {
      const timer = setTimeout(() => { child.kill(); resolvePromise(); }, 5_000);
      child.on('close', () => { clearTimeout(timer); resolvePromise(); });
    });
  }
}
