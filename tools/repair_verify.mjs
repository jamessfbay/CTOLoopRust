// Development only. The raw source pins, not node:vm, define the trust boundary.
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { createContext, runInContext } from 'node:vm';

const candidates = new Map([
  ['unchanged', '603db4dcbf410ab3b11affc4c783716ea65865e2d911628aadef556d4705b825'],
  ['scaled_even', '431f269e9ae662d3a2896c890aaef48d0a8de8c32604b48ce3169a77ac872590'],
  ['always_even', 'ad62d952c9e995902247b5969338d4e1f3f82c6462c3f5463ef3592d2a7e3fe0'],
]);
const checksHash = '3cd64b9e25caddf81054439e6fb2c6d616772e27ca9a767486f17ac00c1e8170';
const checksFile = new URL('../../PERFIT-Bench/data/repair-checks.json', import.meta.url);
const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');

const invariants = [
  [640, 480, 1, 'h264', false, [640, 480]],
  [1280, 720, 0.75, 'h265', false, [960, 540]],
  [642, 482, 0.5, 'h264-mkv', false, [320, 240]],
  [321, 241, 1, 'h264-ts', false, [320, 240]],
  [643, 483, 0.5, 'h265', true, [321.5, 241.5]],
  [643, 483, 0.5, 'vp9', false, [321.5, 241.5]],
];

const preamble = `import type {Codec} from './codec';
import type {LogLevel} from './log-level';
import {Log} from './logger';
import {truthy} from './truthy';

export const validateEvenDimensionsWithCodec = `;

function makeChecker(candidate) {
  if (!candidate.startsWith(preamble)) throw Error('unexpected TypeScript header');
  const source = 'const validateEvenDimensionsWithCodec = ' + candidate.slice(preamble.length);
  const context = createContext(Object.create(null), {
    codeGeneration: { strings: false, wasm: false },
    microtaskMode: 'afterEvaluate',
  });
  const run = (script) => runInContext(script, context, { timeout: 250 });
  // Keep mocks, inputs, function calls and result inspection inside the timed VM.
  run(`"use strict";
    const Log = { verbose() {} };
    const truthy = Boolean;
    ${stripTypeScriptTypes(source)}
    function check([width, height, scale, codec, wantsImageSequence, [w, h]]) {
      try {
        const result = validateEvenDimensionsWithCodec({
          width, height, scale, codec, wantsImageSequence, indent: false, logLevel: 'info'
        });
        return result.actualWidth === w && result.actualHeight === h;
      } catch {
        return false;
      }
    }`);
  return (row) => run(`check(${JSON.stringify(row)})`);
}

function verify(input) {
  if (!input || Object.keys(input).length !== 3 ||
      !['strategy', 'candidate', 'candidate_sha256'].every((key) => Object.hasOwn(input, key))) {
    throw Error('invalid request fields');
  }
  const { strategy, candidate, candidate_sha256 } = input;
  if (!candidates.has(strategy) || typeof candidate !== 'string' ||
      candidate_sha256 !== candidates.get(strategy) || sha256(candidate) !== candidate_sha256) {
    throw Error('candidate does not match pinned strategy');
  }
  const bytes = readFileSync(checksFile);
  if (sha256(bytes) !== checksHash) throw Error('checks digest mismatch');
  const cases = JSON.parse(bytes.toString('utf8'));
  if (!Array.isArray(cases) || cases.length !== 13) throw Error('invalid check count');
  const check = makeChecker(candidate);
  return {
    strategy, candidate_sha256,
    upstream: cases.map(check),
    invariants: invariants.map(check),
    checks_sha256: checksHash,
  };
}

try {
  if (process.versions.node.split('.')[0] !== '24') throw Error('Node 24 required');
  if (process.env.NODE_ENV?.trim().toLowerCase() === 'production' ||
      process.env.NOX_DEPLOY_LEARNING === '1') throw Error('development only');
  const chunks = [];
  let size = 0;
  for await (const chunk of process.stdin) {
    size += chunk.length;
    if (size > 65536) throw Error('request too large');
    chunks.push(chunk);
  }
  const input = new TextDecoder('utf-8', { fatal: true }).decode(Buffer.concat(chunks));
  let request;
  try {
    request = JSON.parse(input);
  } catch {
    throw Error('invalid JSON');
  }
  // JSON.parse collapses duplicate fields. This flat packet has exactly three separators.
  const punctuation = input.replace(/"(?:[^"\\]|\\.)*"/g, '');
  if (punctuation.split(':').length !== 4) throw Error('invalid field count');
  console.log(JSON.stringify(verify(request)));
} catch (error) {
  console.log(JSON.stringify({ error: error.message }));
  process.exitCode = 1;
}
