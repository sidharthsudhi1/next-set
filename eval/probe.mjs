// Checks that the model behind a deployed /agent can do what the agent loop
// needs, before anything is built on it:
//
//   ZERO_ONE_CODE=... AGENT_URL=https://<your-worker>.workers.dev/agent node eval/probe.mjs
//
// Five checks: routing, a propose_change call, a final answer after a tool
// result, a check verdict, and text with the tools off. The requests are the
// contract's (contract/agent/requests). Prints PASS or FAIL with the time of
// each call, then the tokens the model reported, and saves every reply to
// eval/results/probe-<time>.json. Run it again after changing AGENT_MODEL in
// worker/wrangler.toml.

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const CODE = process.env.ZERO_ONE_CODE;
const AGENT_URL = process.env.AGENT_URL;
// Must be one of the Worker's ALLOWED_ORIGINS; the local test address is.
const ORIGIN = process.env.COACH_ORIGIN ?? 'http://localhost:8080';
if (!CODE || !AGENT_URL) {
  console.error('Set ZERO_ONE_CODE (your access code) and AGENT_URL (your Worker address ending in /agent).');
  process.exit(2);
}

const contract = (name) => JSON.parse(readFileSync(new URL(`../contract/agent/${name}.json`, import.meta.url), 'utf8'));
const { kinds } = contract('names');
const user = (content) => ({ role: 'user', content });
const short = (text) => (text.length > 120 ? `${text.slice(0, 117)}...` : text);

// Every call, kept for the results file.
const calls = [];
/** Sends one /agent request; returns the reply and how long it took. */
async function send(body) {
  const start = performance.now();
  const res = await fetch(AGENT_URL, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-Coach-Code': CODE, Origin: ORIGIN },
    body: JSON.stringify(body),
  });
  const text = await res.text();
  const seconds = ((performance.now() - start) / 1000).toFixed(1);
  const call = { step: body.step, ...(body.intent && { intent: body.intent }), ...(body.final && { final: true }), seconds: Number(seconds) };
  calls.push(call);
  if (!res.ok) {
    call.error = `${res.status}: ${text}`;
    throw new Error(`/agent answered ${res.status}: ${text}`);
  }
  call.reply = JSON.parse(text);
  return { reply: call.reply, seconds };
}

// Canned answers to the lookup tools, for the contract's sample athlete.
const LOOKUP = {
  week_status:
    'Week 4 of 6. Done: Upper A (Mon 7 Dec). Left: Lower A, Upper B, Lower B. ' +
    'Hard sets so far, against a target of 12: Chest 3, Back 3, Shoulders 0, Quads 0, Hamstrings 0, Glutes 0.',
  exercise_history: 'Bench Press, 2 Dec: 60 kg × 10, 10, 9 (2 reps in reserve). Next: 62.5 kg × 8, because the last session reached the top of the 6–10 range.',
};

const checks = [
  [
    'route returns a valid intent for 3 messages',
    async () => {
      const asks = [
        [contract('requests/route').messages, 'change'],
        [[user('Why is my next bench session heavier than the last one?')], 'ask'],
        [[user('Thanks, that helps!')], 'chat'],
      ];
      let ok = true;
      const times = [];
      const notes = [];
      for (const [messages, expected] of asks) {
        const { reply, seconds } = await send({ step: 'route', context: '', messages });
        times.push(seconds);
        ok &&= !reply.fallback;
        const said = messages.at(-1).content;
        const got = reply.fallback ? `${reply.intent} (fallback: the answer was not an intent)` : reply.intent;
        notes.push(`"${short(said)}" → ${got}${reply.intent === expected ? '' : `, expected ${expected}`}`);
      }
      return { ok, times, notes };
    },
  ],
  [
    'act(change) calls propose_change with arguments that parse',
    async () => {
      // As in the app's loop, a lookup gets an answer and the model goes on: up to 3 rounds.
      const body = contract('requests/act-first');
      const times = [];
      const notes = [];
      for (let round = 1; round <= 3; round++) {
        const { reply, seconds } = await send(body);
        times.push(seconds);
        const call = reply.tool_calls.find((c) => c.function.name === 'propose_change');
        if (call) {
          let args = null;
          try {
            args = JSON.parse(call.function.arguments);
          } catch {
            // Not JSON: a fail.
          }
          notes.push(`round ${round}: propose_change ${call.function.arguments}`);
          return { ok: kinds.includes(args?.change), times, notes };
        }
        if (!reply.tool_calls.length) {
          notes.push(`round ${round}: no tool call; text "${short(reply.content)}"`);
          return { ok: false, times, notes };
        }
        notes.push(`round ${round}: ${reply.tool_calls.map((c) => `${c.function.name} ${c.function.arguments}`).join(', ')}`);
        body.messages = [
          ...body.messages,
          { role: 'assistant', content: reply.content, tool_calls: reply.tool_calls },
          ...reply.tool_calls.map((c) => ({ role: 'tool', tool_call_id: c.id, content: LOOKUP[c.function.name] ?? 'OK.' })),
        ];
      }
      notes.push('no propose_change call in 3 rounds');
      return { ok: false, times, notes };
    },
  ],
  [
    'a tool result leads to a final text',
    async () => {
      const { reply, seconds } = await send(contract('requests/act-tool-results'));
      const ok = reply.content.trim() !== '' && reply.tool_calls.length === 0;
      const notes = [`text "${short(reply.content)}"`];
      if (reply.tool_calls.length) notes.push(`more tool calls: ${reply.tool_calls.map((c) => c.function.name).join(', ')}`);
      return { ok, times: [seconds], notes };
    },
  ],
  [
    'check returns a valid verdict',
    async () => {
      const { reply, seconds } = await send(contract('requests/check'));
      const notes = [`${reply.verdict}${reply.fallback ? ' (fallback: the answer was not a verdict)' : ''}`];
      for (const p of reply.problems) notes.push(`${p.rule}: "${short(p.quote)}" → ${short(p.fix)}`);
      return { ok: !reply.fallback, times: [seconds], notes };
    },
  ],
  [
    'final: true returns text',
    async () => {
      // The Worker drops tool calls on a final round, so no text means the
      // model ignored tool_choice "none" or wrote nothing.
      const { reply, seconds } = await send(contract('requests/act-final'));
      return { ok: reply.content.trim() !== '', times: [seconds], notes: [`text "${short(reply.content)}"`] };
    },
  ],
];

let passed = 0;
const results = [];
for (const [name, check] of checks) {
  const from = calls.length;
  let result;
  try {
    result = await check();
  } catch (e) {
    result = { ok: false, times: [], notes: [e.message] };
  }
  if (result.ok) passed++;
  results.push({ check: name, pass: result.ok, notes: result.notes, calls: calls.slice(from) });
  const times = result.times.length ? `  (${result.times.map((s) => `${s} s`).join(', ')})` : '';
  console.log(`${result.ok ? 'PASS' : 'FAIL'}  ${name}${times}`);
  for (const note of result.notes) console.log(`        ${note}`);
}

const usages = calls.map((c) => c.reply?.usage).filter(Boolean);
const sum = (key) => usages.reduce((n, u) => n + (Number(key(u)) || 0), 0);
const reasoning = sum((u) => u.completion_tokens_details?.reasoning_tokens);
console.log(`\n${passed} of ${checks.length} passed`);
console.log(`Tokens: ${sum((u) => u.prompt_tokens)} in, ${sum((u) => u.completion_tokens)} out, over ${usages.length} calls`);
console.log(reasoning ? `Reasoning tokens: ${reasoning}, so the model thinks before answering` : 'No reasoning tokens reported');
const dir = new URL('results/', import.meta.url);
mkdirSync(dir, { recursive: true });
const file = new URL(`probe-${new Date().toISOString().replaceAll(':', '-')}.json`, dir);
writeFileSync(file, JSON.stringify({ url: AGENT_URL, passed, of: checks.length, results }, null, 2));
console.log(`Replies and checks: ${fileURLToPath(file)}`);
process.exitCode = passed === checks.length ? 0 : 1;
