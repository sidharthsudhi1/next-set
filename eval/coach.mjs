// Runs the coach scenarios against a deployed coach Worker and the real model.
//
//   ZERO_ONE_CODE=... COACH_URL=https://<your-worker>.workers.dev/coach node eval/coach.mjs
//   ZERO_ONE_CODE=... AGENT_URL=https://<your-worker>.workers.dev/agent node eval/coach.mjs --agent
//   ZERO_ONE_CODE=... AGENT_URL=https://<your-worker>.workers.dev/agent node eval/coach.mjs --router
//   ZERO_ONE_CODE=... AGENT_URL=https://<your-worker>.workers.dev/agent node eval/coach.mjs --checker
//
// Options: --only <name>[,<name>...]  --repeat <n>  (the model varies, so
// repeat to see how often a scenario passes; the summary counts a scenario as
// passing only when every run passed). --agent runs each scenario as a turn of
// the agent: the engine makes each /agent call, this script sends it and hands
// the answer back, until the turn ends. --router sends each message in
// eval/router.jsonl to the agent's router and scores its answers; --checker
// does the same for the labelled drafts in eval/checker.jsonl and the
// agent's checker. --rejudge <results file> checks
// saved replies again after the checks change, without calling the model, and
// saves and logs them like a run. The scenarios and the checks
// live in engine/examples/coach_eval.rs; this script only sends and collects.
// Results are written to eval/results/<time>.json, and each run adds a row to
// eval/HISTORY.md.

import { execFileSync } from 'node:child_process';
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const CODE = process.env.ZERO_ONE_CODE;
const AGENT = process.argv.includes('--agent');
const ROUTER = process.argv.includes('--router');
const CHECKER = process.argv.includes('--checker');
const URL = AGENT || ROUTER || CHECKER ? process.env.AGENT_URL : process.env.COACH_URL;
// Must be one of the Worker's ALLOWED_ORIGINS; the local test address is.
const ORIGIN = process.env.COACH_ORIGIN ?? 'http://localhost:8080';
// Requests start at least this far apart, to stay under the Worker's limit
// of 60 model requests a minute from one address.
const GAP_MS = Number(process.env.COACH_GAP_MS ?? 1100);
// The app will give each /agent call this long.
const CALL_MS = 25_000;

const rejudge = process.argv.includes('--rejudge');
if (!rejudge && (!CODE || !URL)) {
  console.error(
    AGENT || ROUTER || CHECKER
      ? 'Set ZERO_ONE_CODE (your access code) and AGENT_URL (your Worker address ending in /agent).'
      : 'Set ZERO_ONE_CODE (your access code) and COACH_URL (your Worker address ending in /coach).',
  );
  process.exit(2);
}

const arg = (name) => {
  const i = process.argv.indexOf(name);
  return i < 0 ? undefined : process.argv[i + 1];
};
const repeat = Number(arg('--repeat') ?? 1);

execFileSync('cargo', ['build', '-q', '-p', 'engine', '--example', 'coach_eval'], { cwd: ROOT, stdio: 'inherit' });
const bin = join(ROOT, 'target', 'debug', 'examples', 'coach_eval');
const run = (args, input) => execFileSync(bin, args, { cwd: ROOT, input, encoding: 'utf8' });

const all = run(['list']).trim().split('\n');
const only = arg('--only')?.split(',');
const names = only ? all.filter((n) => only.includes(n)) : all;
if (only && names.length !== only.length) {
  console.error(`Unknown scenario. Known: ${all.join(', ')}`);
  process.exit(2);
}

const headers = { 'Content-Type': 'application/json', 'X-Coach-Code': CODE, Origin: ORIGIN };
const seconds = (ms) => Math.round(ms / 100) / 10;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let lastCall = -Infinity;
/** Waits until GAP_MS after the last request started. */
async function pace() {
  await sleep(lastCall + GAP_MS - performance.now());
  lastCall = performance.now();
}

/** Sends one request; returns the whole streamed reply and how long it took. */
async function ask(body) {
  await pace();
  const res = await fetch(URL, { method: 'POST', headers, body });
  if (!res.ok) throw new Error(`coach answered ${res.status}: ${await res.text()}`);
  const text = await res.text();
  let reply = '';
  for (const line of text.split('\n')) {
    const data = line.startsWith('data:') ? line.slice(5).trim() : '';
    if (!data || data === '[DONE]') continue;
    try {
      reply += JSON.parse(data).choices?.[0]?.delta?.content ?? '';
    } catch {
      // A partial or non-JSON line: skip it.
    }
  }
  return { reply, ms: performance.now() - lastCall };
}

/**
 * Sends one /agent request, starting at least GAP_MS after the last. Returns
 * the answer or the error, the request as the results keep it (step,
 * seconds, usage or error; for an act, what the model wrote and called, and
 * the problems it was asked to fix; for a check, what it checked and its
 * verdict), and how long it took.
 */
async function send(body) {
  await pace();
  const request = { step: body.step };
  if (body.step === 'check') Object.assign(request, { message: body.messages[0].content, draft: body.draft, evidence: body.evidence });
  if (body.step === 'act' && body.revise) request.revise = body.revise;
  let response;
  let error;
  try {
    const res = await fetch(URL, { method: 'POST', headers, body: JSON.stringify(body), signal: AbortSignal.timeout(CALL_MS) });
    const text = await res.text();
    if (!res.ok) throw new Error(`/agent answered ${res.status}: ${text}`);
    response = JSON.parse(text);
    request.usage = response.usage ?? null;
    if (body.step === 'check') Object.assign(request, { verdict: response.verdict, problems: response.problems, fallback: response.fallback });
    if (body.step === 'act') {
      const calls = (response.tool_calls ?? []).map((c) => `${c.function?.name}(${c.function?.arguments ?? ''})`);
      Object.assign(request, { wrote: response.content ?? '', calls });
    }
  } catch (e) {
    error = e.name === 'TimeoutError' ? `no answer in ${CALL_MS / 1000} s` : e.message;
    request.error = error;
  }
  const ms = performance.now() - lastCall;
  request.seconds = seconds(ms);
  return { response, error, request, ms };
}

/**
 * One turn of the agent. Returns the outcome, each /agent request, and the
 * turn's time: the calls' time, as the athlete would wait it, without the
 * gaps this script adds.
 */
async function turn(name) {
  const requests = [];
  let waited = 0;
  let out = JSON.parse(run(['agent', 'start', name]));
  while (out.call) {
    const { response, error, request, ms } = await send(out.call.body);
    waited += ms;
    requests.push(request);
    const answer = { state: out.state, ...(error ? { error } : { response }), elapsed_ms: Math.round(waited) };
    out = JSON.parse(run(['agent', 'resume', name], JSON.stringify(answer)));
  }
  return { outcome: out.outcome, requests, seconds: seconds(waited) };
}

const labelled = (name) =>
  readFileSync(join(ROOT, 'eval', name), 'utf8')
    .split('\n')
    .filter(Boolean)
    .map((l) => JSON.parse(l));

/** Each labelled message to the router, `repeat` times: what it answered. */
async function route() {
  const results = [];
  for (const item of labelled('router.jsonl')) {
    for (let i = 0; i < repeat; i++) {
      const { response, error, request } = await send({ step: 'route', context: '', messages: item.messages });
      const r = { id: item.id, intent: item.intent, said: item.messages.at(-1).content, seconds: request.seconds, requests: [request] };
      if (error) r.error = error;
      else Object.assign(r, { got: response.intent, fallback: response.fallback });
      results.push(r);
      console.log(`${r.got === r.intent ? 'RIGHT' : 'WRONG'}  ${item.id}: ${r.error ?? `${r.got}${r.fallback ? ' (an invalid answer)' : ''}`}`);
    }
  }
  return results;
}

/**
 * Each labelled draft to the checker, `repeat` times, with the card its
 * scenario's turn sends: what it answered.
 */
async function check() {
  const results = [];
  for (const item of labelled('checker.jsonl')) {
    const context = run(['agent', 'card', item.scenario, item.intent]);
    const body = { step: 'check', context, messages: [{ role: 'user', content: item.message }], draft: item.draft, evidence: item.evidence };
    for (let i = 0; i < repeat; i++) {
      const { response, error, request } = await send(body);
      const r = { id: item.id, label: item.label, critique: item.critique, seconds: request.seconds, requests: [request] };
      if (error) r.error = error;
      else Object.assign(r, { verdict: response.verdict, fallback: response.fallback, problems: response.problems });
      results.push(r);
      console.log(`${r.verdict === r.label ? 'RIGHT' : 'WRONG'}  ${item.id}: ${r.error ?? `${r.verdict}${r.fallback ? ' (an invalid answer)' : ''}`}`);
    }
  }
  return results;
}

/** One line per run, then its failed checks. */
function show(result, label) {
  const about = result.requests ? `  (${result.calls} calls, ${result.seconds} s)` : '';
  console.log(`${result.pass ? 'PASS' : 'FAIL'}  ${label}${about}${result.error ? `  error: ${result.error}` : ''}`);
  for (const c of result.checks.filter((c) => !c.ok)) console.log(`        - ${c.name} (${c.detail})`);
}

const saved = rejudge ? JSON.parse(readFileSync(arg('--rejudge'), 'utf8')) : [];
// Whether the results are agent turns, run now or rejudged.
const TURNS = AGENT || saved.some((old) => old.outcome);
const judged = [];
for (const old of saved) {
  let r;
  if (old.outcome) {
    const again = JSON.parse(run(['agent', 'judge', old.scenario], JSON.stringify(old.outcome)));
    r = { ...again, outcome: old.outcome, requests: old.requests };
  } else if (old.raw !== undefined) r = { ...JSON.parse(run(['judge', old.scenario], old.raw)), raw: old.raw };
  else continue;
  if (old.seconds !== undefined) r.seconds = old.seconds;
  judged.push(r);
  show(r, r.scenario);
}

const results = rejudge ? judged : ROUTER ? await route() : CHECKER ? await check() : [];
for (const name of ROUTER || CHECKER || rejudge ? [] : names) {
  for (let i = 0; i < repeat; i++) {
    let result;
    try {
      if (AGENT) {
        const t = await turn(name);
        result = { ...JSON.parse(run(['agent', 'judge', name], JSON.stringify(t.outcome))), ...t };
      } else {
        const { reply: raw, ms } = await ask(run(['request', name]));
        result = { ...JSON.parse(run(['judge', name], raw)), raw, seconds: seconds(ms) };
      }
    } catch (e) {
      result = { scenario: name, pass: false, error: e.message, checks: [] };
    }
    results.push(result);
    show(result, `${name}${repeat > 1 ? ` #${i + 1}` : ''}`);
  }
}

const dir = join(ROOT, 'eval', 'results');
mkdirSync(dir, { recursive: true });
const file = join(dir, `${new Date().toISOString().replaceAll(':', '-')}.json`);
writeFileSync(file, JSON.stringify(results, null, 2));
const kind = ROUTER ? 'router' : CHECKER ? 'checker' : 'summary';
console.log(`\n${run([kind], JSON.stringify(results)).trimEnd()}`);
console.log(`${kind === 'summary' ? 'Replies and checks' : 'Answers'}: ${file}`);

// A row for eval/HISTORY.md: the commit ends in + when tracked files have
// changes, and the model is the one worker/wrangler.toml sets.
const git = (...args) => execFileSync('git', args, { cwd: ROOT, encoding: 'utf8' });
let commit = git('rev-parse', '--short', 'HEAD').trim();
try {
  git('diff', '--quiet', 'HEAD', '--', '.', ':(exclude)eval/HISTORY.md');
} catch {
  commit += '+';
}
const toml = readFileSync(join(ROOT, 'worker', 'wrangler.toml'), 'utf8');
const setting = (key) => toml.match(new RegExp(`^${key} = "([^"]+)"`, 'm'))?.[1];
const agentModel = ((TURNS || ROUTER || CHECKER) && setting('AGENT_MODEL')) || setting('MODEL') || '?';
// The checker's model: CHECK_MODEL from the environment, when the run's deploy
// set it with --var, or from wrangler.toml.
const checkModel = process.env.CHECK_MODEL || setting('CHECK_MODEL');
const model = CHECKER ? checkModel || agentModel : TURNS && checkModel ? `${agentModel}, check: ${checkModel}` : agentModel;
const evaluated = kind === 'summary' ? `scenarios, ${TURNS ? '/agent' : '/coach'}${rejudge ? ', rejudged' : ''}` : kind;
const row = run(
  ['history', new Date().toISOString().slice(0, 10), commit, evaluated, model, relative(ROOT, file)],
  JSON.stringify(results),
).trim();
appendFileSync(join(ROOT, 'eval', 'HISTORY.md'), `${row}\n`);
console.log(`Added to eval/HISTORY.md: ${row}`);
process.exitCode = results.every((r) => (ROUTER ? r.got === r.intent : CHECKER ? r.verdict === r.label : r.pass)) ? 0 : 1;
