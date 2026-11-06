#!/usr/bin/env node
// M3.5 end-to-end smoke: start `ude mcp --stdio`, create a document, add a rect
// and a blended ellipse, render PNG/JPEG/WebP, export PSD, save the document.
// No local absolute paths in this file.

import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '..', '..');
const bin = process.env.UDE_BIN ?? join(repo, 'engine', 'target', 'debug', 'ude.exe');
const workspace = process.env.UDE_WORKSPACE ?? resolve(repo, '..', 'output');

await mkdir(workspace, { recursive: true });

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
let childError = null;

const lines = createInterface({ input: child.stdout });
lines.on('line', (line) => {
  if (line.trim() === '') return;
  let message;
  try {
    message = JSON.parse(line);
  } catch (error) {
    console.error('bad JSON from engine:', line, error.message);
    return;
  }
  if (message.id === undefined) return;
  const waiter = pending.get(message.id);
  if (waiter === undefined) return;
  pending.delete(message.id);
  clearTimeout(waiter.timer);
  if (message.error) waiter.reject(new Error(`${message.error.code}: ${message.error.message}`));
  else waiter.resolve(message.result);
});

child.on('error', (error) => {
  childError = error;
  for (const waiter of pending.values()) {
    clearTimeout(waiter.timer);
    waiter.reject(error);
  }
  pending.clear();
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
  const message = JSON.stringify({ jsonrpc: '2.0', id, method, params });
  child.stdin.write(`${message}\n`);
  return new Promise((resolvePromise, rejectPromise) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      rejectPromise(new Error(`${method} timed out`));
    }, 60_000);
    pending.set(id, { resolve: resolvePromise, reject: rejectPromise, timer });
  });
}

function notify(method, params = {}) {
  child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', method, params })}\n`);
}

function textJson(result) {
  const text = (result.content ?? []).find((item) => item.type === 'text')?.text;
  if (text === undefined) throw new Error('tool result has no text content');
  return JSON.parse(text);
}

function imageBytes(result) {
  const image = (result.content ?? []).find((item) => item.type === 'image');
  if (image === undefined) throw new Error('tool result has no image content');
  return Buffer.from(image.data, 'base64');
}

async function callTool(name, args = {}) {
  const result = await send('tools/call', { name, arguments: args });
  if (result.isError === true) {
    const text = (result.content ?? []).find((item) => item.type === 'text')?.text;
    throw new Error(`${name} failed: ${text ?? 'unknown error'}`);
  }
  return result;
}

try {
  const init = await send('initialize', {
    protocolVersion: '2026-07-28',
    capabilities: {},
    clientInfo: { name: 'mcp-smoke', version: '0.1.0' },
  });
  console.log(`server: ${init.serverInfo.name} ${init.serverInfo.version} (${init.protocolVersion})`);
  notify('notifications/initialized');

  const list = await send('tools/list');
  console.log(`tools: ${list.tools.map((tool) => tool.name).join(', ')}`);

  const fontResource = await send('resources/read', { uri: 'design://fonts' });
  const fonts = JSON.parse(fontResource.contents[0].text);
  if (!fonts.summary || fonts.summary.faces === 0) {
    throw new Error('design://fonts returned no installed fonts');
  }
  console.log(`fonts: ${fonts.summary.families} families / ${fonts.summary.faces} faces`);

  const caps = textJson(await callTool('capabilities'));
  if (!caps.fonts || caps.fonts.faces === 0) {
    throw new Error('capabilities returned no OS font summary');
  }
  console.log(`capability fonts: ${caps.fonts.families} families / ${caps.fonts.faces} faces`);

  const created = textJson(await callTool('doc_create', {
    width: 800,
    height: 600,
    background: '#F2F2EC',
  }));
  console.log(`doc: ${JSON.stringify(created.canvas)}`);

  await callTool('layer_add', {
    id: 'band',
    x: 80,
    y: 120,
    w: 640,
    h: 220,
    fill: '#20241C',
  });
  await callTool('ellipse_add', {
    id: 'disc',
    x: 460,
    y: 180,
    w: 360,
    h: 360,
    fill: '#B45A3C',
    opacity: 0.72,
    blend: 'multiply',
  });
  await callTool('text_add', {
    id: 'title',
    x: 80,
    y: 390,
    w: 640,
    h: 70,
    text: 'UDE M2 · TEXT',
    size: 44,
    font: 'Arial',
    weight: 600,
    color: '#20241C',
    align: 'left',
  });
  await callTool('effect_add', {
    layer_id: 'title',
    type: 'dropShadow',
    color: '#000000',
    opacity: 0.35,
    angle: 135,
    distance: 6,
    size: 10,
  });
  await callTool('effect_add', {
    layer_id: 'band',
    type: 'bevel',
    size: 6,
    soften: 1,
    depth: 1,
    highlight: '#FFFFFF',
    shadow: '#000000',
  });
  console.log('layers: band + bevel, disc (multiply), title text + dropShadow');
  await callTool('filter_add', {
    type: 'filmGrain',
    intensity: 0.14,
    amount: 0.5,
    seed: 11,
  });

  const preview = await callTool('render_preview', {
    scale: 0.75,
    format: 'png',
    path: 'cache/m2-smoke.png',
  });
  const previewInfo = textJson(preview);
  const png = imageBytes(preview);
  if (!png.subarray(0, 4).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47]))) {
    throw new Error('PNG signature missing');
  }
  const copyPath = join(workspace, 'cache', 'm2-smoke.from-mcp.png');
  await writeFile(copyPath, png);
  console.log(`png: ${previewInfo.path} (${png.length} bytes)`);
  console.log(`report: ${JSON.stringify(previewInfo.report)}`);
  console.log(`image-copy: ${copyPath}`);

  const jpeg = await callTool('render_preview', {
    format: 'jpeg',
    quality: 85,
    path: 'cache/m2-smoke.jpg',
  });
  const jpegInfo = textJson(jpeg);
  const jpegBytes = imageBytes(jpeg);
  if (jpegBytes[0] !== 0xff || jpegBytes[1] !== 0xd8) {
    throw new Error('JPEG signature missing');
  }
  console.log(`jpeg: ${jpegInfo.path} (${jpegBytes.length} bytes)`);

  const webp = await callTool('render_preview', {
    format: 'webp',
    path: 'cache/m2-smoke.webp',
  });
  const webpInfo = textJson(webp);
  const webpBytes = imageBytes(webp);
  if (webpBytes.subarray(0, 4).toString('ascii') !== 'RIFF') {
    throw new Error('WebP signature missing');
  }
  console.log(`webp: ${webpInfo.path} (${webpBytes.length} bytes)`);

  const psd = textJson(await callTool('render_export', {
    format: 'psd',
    path: 'cache/m2-smoke.psd',
  }));
  const psdBytes = await readFile(join(workspace, 'cache', 'm2-smoke.psd'));
  if (psdBytes.subarray(0, 4).toString('ascii') !== '8BPS') {
    throw new Error('PSD signature missing');
  }
  console.log(
    `psd: ${psd.path} (${psdBytes.length} bytes, ${psd.psd.layerCount} layers, limitations ${psd.psd.limitations.join(',')})`,
  );

  const saved = textJson(await callTool('doc_save', {
    path: 'projects/m2-smoke/design.json',
  }));
  console.log(`saved: ${saved.path} (${saved.bytes} bytes)`);

  const beforeUndo = textJson(await callTool('doc_get', {}));
  await callTool('undo', {});
  const afterUndo = textJson(await callTool('doc_get', {}));
  await callTool('redo', {});
  const afterRedo = textJson(await callTool('doc_get', {}));
  const beforeCount = beforeUndo.document.composition.filters.length;
  const undoCount = afterUndo.document.composition.filters.length;
  const redoCount = afterRedo.document.composition.filters.length;
  if (!(beforeCount === 1 && undoCount === 0 && redoCount === 1)) {
    throw new Error(`undo/redo mismatch: ${beforeCount}/${undoCount}/${redoCount}`);
  }
  console.log(`undo/redo filters: ${beforeCount} -> ${undoCount} -> ${redoCount}`);

  const asyncStarted = textJson(await callTool('render_export', {
    format: 'png',
    async: true,
    path: 'cache/m2-smoke-async.png',
  }));
  let asyncJob = null;
  for (let attempt = 0; attempt < 100; attempt += 1) {
    await new Promise((resolvePromise) => setTimeout(resolvePromise, 50));
    asyncJob = textJson(await callTool('job_status', { id: asyncStarted.jobId }));
    const state = asyncJob.job.state;
    if (state === 'succeeded' || state === 'failed' || state === 'cancelled') break;
  }
  if (asyncJob === null || asyncJob.job.state !== 'succeeded') {
    throw new Error(`async export failed: ${JSON.stringify(asyncJob)}`);
  }
  console.log(`async job: ${asyncStarted.jobId} (${asyncJob.job.bytes} bytes)`);

  await callTool('timeline_set_duration', { frames: 6, fps: '12/1' });
  await callTool('keyframe_set', { layer_id: 'band', property: 'x', frame: 0, value: 80 });
  await callTool('keyframe_set', { layer_id: 'band', property: 'x', frame: 5, value: 120 });
  const videoStarted = textJson(await callTool('video_export', {
    format: 'mp4',
    scale: 0.5,
    hardCancel: true,
    path: 'cache/m2-smoke.mp4',
  }));
  let videoJob = null;
  for (let attempt = 0; attempt < 200; attempt += 1) {
    await new Promise((resolvePromise) => setTimeout(resolvePromise, 50));
    videoJob = textJson(await callTool('job_status', { id: videoStarted.jobId }));
    const state = videoJob.job.state;
    if (state === 'succeeded' || state === 'failed' || state === 'cancelled') break;
  }
  if (videoJob === null || videoJob.job.state !== 'succeeded') {
    throw new Error(`video export failed: ${JSON.stringify(videoJob)}`);
  }
  const videoBytes = await readFile(join(workspace, 'cache', 'm2-smoke.mp4'));
  if (videoBytes.subarray(4, 8).toString('ascii') !== 'ftyp') {
    throw new Error('MP4 ftyp box missing');
  }
  console.log(`video: ${videoStarted.jobId} (${videoBytes.length} bytes)`);
  console.log('M3.6 smoke OK');
} catch (error) {
  console.error(`M3.5 smoke FAILED: ${error.message}`);
  if (childError !== null) console.error(childError);
  process.exitCode = 1;
} finally {
  child.stdin.end();
  if (!closed) {
    await new Promise((resolvePromise) => {
      const timer = setTimeout(() => {
        child.kill();
        resolvePromise();
      }, 5_000);
      child.on('close', () => {
        clearTimeout(timer);
        resolvePromise();
      });
    });
  }
}
