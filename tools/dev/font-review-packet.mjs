#!/usr/bin/env node
// Build the minimal packet passed to the dedicated font-review subagent.
import { readFile, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '..', '..');
const page = Number(process.argv[2] ?? '1');
const catalog = process.argv[3] ?? resolve(repo, '..', 'output', 'cache', 'fonts');
const stem = `page-${String(page).padStart(3, '0')}`;
const manifest = JSON.parse(await readFile(join(catalog, `${stem}.json`), 'utf8'));
const packet = {
  task: 'ude-font-review',
  page,
  image: resolve(catalog, `${stem}.png`),
  rules: [
    'Only use the image and slots.',
    'Never claim CJK coverage when cjk_coverage is false.',
    'Use status=unverified when uncertain; do not guess.',
    'Return one JSON object only, matching schema.'
  ],
  schema: {
    annotations: [{
      index: 'integer from slots',
      family: 'exact family from slots',
      serif: 'boolean or null',
      usage: ['title|subtitle|body|caption|ui|code|display|poster|long-text|print|screen'],
      personality: ['short tags'],
      confidence: '0..1',
      status: 'annotated|unverified'
    }]
  },
  slots: manifest.slots.map((slot) => ({
    index: slot.index,
    family: slot.family,
    cjk_coverage: slot.cjk_coverage,
    latin_coverage: slot.latin_coverage
  }))
};
const output = join(catalog, `${stem}-review-packet.json`);
await writeFile(output, JSON.stringify(packet, null, 2));
console.log(output);
