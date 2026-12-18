// Next Set coach proxy. Holds the DeepInfra key so it never reaches the
// browser, checks every caller, and streams back a short, capped answer.
// Also keeps the coach's notes up to date (/memory) and stores the app's
// encrypted backup (/sync). The backup is encrypted on the phone with a key
// made from the access code, so this Worker can store it but never read it.
// /agent runs one step of the coach's agent loop (see agent.js).
// /rest sends the phone a push when a rest ends (see rest.js).
//
// Bindings: BACKUPS is the Workers KV namespace for the backup, REST the
// Durable Object that times rest alerts (see wrangler.toml).
//
// Secrets, set with `npx wrangler secret put <NAME>` and never stored in git:
//   DEEPINFRA_API_KEY  the DeepInfra API key
//   COACH_CODE         access code the app sends; only you know it
//   VAPID_PRIVATE_KEY  signs rest alerts; its public half is VAPID_PUBLIC_KEY

import { AGENT_LIMITS, buildUpstream, shapeResponse, validateAgentBody } from './agent.js';
import { LIMITS, MEMORY_SYSTEM, SYSTEM, TASKS, parseNotes } from './coach.js';
import { REST_LIMITS, RestAlarm, validateRest } from './rest.js';

// Only handlers may be exported here: the Workers runtime refuses to start
// a Worker whose main module exports anything else.
export { RestAlarm };

const DEEPINFRA_URL = 'https://api.deepinfra.com/v1/openai/chat/completions';

const json = (data, status, headers = {}) =>
  new Response(JSON.stringify(data), { status, headers: { ...headers, 'Content-Type': 'application/json' } });

/** Compares two strings in constant time (hashing first hides the length too). */
async function sameText(a, b) {
  const bytes = (s) => crypto.subtle.digest('SHA-256', new TextEncoder().encode(s));
  const [x, y] = (await Promise.all([bytes(a), bytes(b)])).map((d) => new Uint8Array(d));
  let diff = 0;
  for (let i = 0; i < x.length; i++) diff |= x[i] ^ y[i];
  return diff === 0;
}

/** The validated request, or a string saying what is wrong with it. */
async function readBody(request) {
  if (Number(request.headers.get('Content-Length') ?? 0) > LIMITS.body) return 'request too large';
  const text = await request.text();
  if (text.length > LIMITS.body) return 'request too large';
  let data;
  try {
    data = JSON.parse(text);
  } catch {
    return 'request is not JSON';
  }
  const { mode, context, messages } = data ?? {};
  if (!Object.hasOwn(TASKS, mode)) return 'unknown mode';
  if (typeof context !== 'string' || context.length > LIMITS.context) return 'context missing or too long';
  if (!Array.isArray(messages) || messages.length === 0 || messages.length > LIMITS.messages) return 'bad message list';
  for (const m of messages) {
    // Only the athlete and the coach speak; a caller cannot add system messages.
    if (!m || !['user', 'assistant'].includes(m.role) || typeof m.content !== 'string' || m.content.length > LIMITS.message) {
      return 'bad message';
    }
  }
  if (messages.at(-1).role !== 'user') return 'the last message must come from the athlete';
  return { mode, context, messages: messages.map(({ role, content }) => ({ role, content })) };
}

/** The validated /memory request, or a string saying what is wrong with it. */
async function readMemoryBody(request) {
  const text = await request.text();
  if (text.length > LIMITS.body) return 'request too large';
  let data;
  try {
    data = JSON.parse(text);
  } catch {
    return 'request is not JSON';
  }
  const { date, notes, exchange } = data ?? {};
  if (typeof date !== 'string' || date.length > 40) return 'bad date';
  if (!Array.isArray(notes) || notes.length > LIMITS.notes) return 'bad notes';
  if (notes.some((n) => typeof n !== 'string' || n.length > LIMITS.note)) return 'bad note';
  if (!Array.isArray(exchange) || exchange.length === 0 || exchange.length > 2) return 'bad exchange';
  for (const m of exchange) {
    if (!m || !['user', 'assistant'].includes(m.role) || typeof m.content !== 'string' || m.content.length > LIMITS.message) {
      return 'bad message';
    }
  }
  return { date, notes, exchange };
}

async function memory(request, env, cors) {
  const body = await readMemoryBody(request);
  if (typeof body === 'string') return json({ error: body }, 400, cors);
  const said = body.exchange.map((m) => `${m.role === 'user' ? 'Athlete' : 'Coach'}: ${m.content}`).join('\n');
  const current = body.notes.length ? body.notes.map((n) => `- ${n}`).join('\n') : '(none yet)';
  const upstream = await fetch(DEEPINFRA_URL, {
    method: 'POST',
    headers: { Authorization: `Bearer ${env.DEEPINFRA_API_KEY}`, 'Content-Type': 'application/json' },
    body: JSON.stringify({
      model: env.MODEL,
      temperature: 0,
      max_tokens: LIMITS.maxTokens,
      messages: [
        { role: 'system', content: MEMORY_SYSTEM },
        { role: 'user', content: `Today: ${body.date}\n\nCurrent notes:\n${current}\n\nLatest exchange:\n${said}` },
      ],
    }),
  });
  if (!upstream.ok) return json({ error: `coach service error (${upstream.status})` }, 502, cors);
  const reply = (await upstream.json())?.choices?.[0]?.message?.content ?? '';
  const notes = parseNotes(reply);
  if (!notes) return json({ error: 'the coach did not return notes' }, 502, cors);
  return json({ notes }, 200, cors);
}

/** Stores or returns the encrypted backup. One backup, for the one access code. */
async function sync(request, env, cors) {
  if (!env.BACKUPS) return json({ error: 'cloud backup is not set up on this server' }, 501, cors);
  if (request.method === 'GET') {
    const saved = await env.BACKUPS.get('backup');
    // No backup yet: 204, which browsers don't log as a failed request.
    if (saved === null) return new Response(null, { status: 204, headers: cors });
    return new Response(saved, { headers: { ...cors, 'Content-Type': 'application/json', 'Cache-Control': 'no-store' } });
  }
  if (Number(request.headers.get('Content-Length') ?? 0) > LIMITS.backup) return json({ error: 'backup too large' }, 413, cors);
  const text = await request.text();
  if (text.length > LIMITS.backup) return json({ error: 'backup too large' }, 413, cors);
  // Only the envelope can be checked; the contents are encrypted.
  let box;
  try {
    box = JSON.parse(text);
  } catch {
    return json({ error: 'backup is not JSON' }, 400, cors);
  }
  if (box?.v !== 1 || !['salt', 'iv', 'data'].every((k) => typeof box[k] === 'string')) {
    return json({ error: 'not an encrypted backup' }, 400, cors);
  }
  await env.BACKUPS.put('backup', text);
  return new Response(null, { status: 204, headers: cors });
}

/** One step of the agent loop: a single model call, not streamed. */
async function agent(request, env, cors) {
  if (Number(request.headers.get('Content-Length') ?? 0) > AGENT_LIMITS.body) return json({ error: 'request too large' }, 400, cors);
  const text = await request.text();
  if (text.length > AGENT_LIMITS.body) return json({ error: 'request too large' }, 400, cors);
  let data;
  try {
    data = JSON.parse(text);
  } catch {
    return json({ error: 'request is not JSON' }, 400, cors);
  }
  const body = validateAgentBody(data);
  if (typeof body === 'string') return json({ error: body }, 400, cors);
  let upstream;
  try {
    upstream = await fetch(DEEPINFRA_URL, {
      method: 'POST',
      headers: { Authorization: `Bearer ${env.DEEPINFRA_API_KEY}`, 'Content-Type': 'application/json' },
      body: JSON.stringify(buildUpstream(body, env)),
    });
  } catch {
    return json({ error: 'coach service unreachable' }, 502, cors);
  }
  if (!upstream.ok) return json({ error: `coach service error (${upstream.status})` }, 502, cors);
  let answer;
  try {
    answer = await upstream.json();
  } catch {
    return json({ error: 'coach service error (bad answer)' }, 502, cors);
  }
  return json(shapeResponse(body, answer), 200, cors);
}

/** Rest alerts: GET the key to subscribe with, PUT an alert, DELETE it. */
async function rest(request, env, cors) {
  if (!env.REST || !env.VAPID_PUBLIC_KEY || !env.VAPID_PRIVATE_KEY) {
    return json({ error: 'rest alerts are not set up on this server' }, 501, cors);
  }
  if (request.method === 'GET') return json({ key: env.VAPID_PUBLIC_KEY }, 200, cors);
  const stub = env.REST.get(env.REST.idFromName('rest'));
  if (request.method === 'DELETE') {
    await stub.fetch('https://rest/', { method: 'DELETE' });
    return new Response(null, { status: 204, headers: cors });
  }
  if (Number(request.headers.get('Content-Length') ?? 0) > REST_LIMITS.body) return json({ error: 'request too large' }, 400, cors);
  const text = await request.text();
  if (text.length > REST_LIMITS.body) return json({ error: 'request too large' }, 400, cors);
  let data;
  try {
    data = JSON.parse(text);
  } catch {
    return json({ error: 'request is not JSON' }, 400, cors);
  }
  const alert = validateRest(data);
  if (typeof alert === 'string') return json({ error: alert }, 400, cors);
  await stub.fetch('https://rest/', { method: 'PUT', body: JSON.stringify(alert) });
  return new Response(null, { status: 204, headers: cors });
}

const ROUTES = {
  'POST /coach': 'coach',
  'POST /memory': 'memory',
  'POST /agent': 'agent',
  'GET /sync': 'sync',
  'PUT /sync': 'sync',
  'GET /rest': 'rest',
  'PUT /rest': 'rest',
  'DELETE /rest': 'rest',
};

export default {
  async fetch(request, env) {
    const origin = request.headers.get('Origin') ?? '';
    const allowed = (env.ALLOWED_ORIGINS ?? '').split(',').map((s) => s.trim()).filter(Boolean);
    if (!allowed.includes(origin)) return json({ error: 'origin not allowed' }, 403);
    const cors = { 'Access-Control-Allow-Origin': origin, Vary: 'Origin' };

    if (request.method === 'OPTIONS') {
      return new Response(null, {
        status: 204,
        headers: {
          ...cors,
          'Access-Control-Allow-Methods': 'GET, PUT, POST, DELETE',
          'Access-Control-Allow-Headers': 'content-type, x-coach-code',
          'Access-Control-Max-Age': '600',
        },
      });
    }
    const route = ROUTES[`${request.method} ${new URL(request.url).pathname}`];
    if (!route) return json({ error: 'not found' }, 404, cors);
    if (!env.COACH_CODE || !(await sameText(request.headers.get('X-Coach-Code') ?? '', env.COACH_CODE))) {
      return json({ error: 'wrong access code' }, 401, cors);
    }
    // Backups and rest alerts don't spend model tokens, so only coach, memory and agent calls count.
    if (env.LIMITER && route !== 'sync' && route !== 'rest') {
      const { success } = await env.LIMITER.limit({ key: request.headers.get('CF-Connecting-IP') ?? 'unknown' });
      if (!success) return json({ error: 'too many requests, try again in a minute' }, 429, cors);
    }
    if (route === 'sync') return sync(request, env, cors);
    if (route === 'rest') return rest(request, env, cors);
    if (route === 'memory') return memory(request, env, cors);
    if (route === 'agent') return agent(request, env, cors);
    const body = await readBody(request);
    if (typeof body === 'string') return json({ error: body }, 400, cors);

    const upstream = await fetch(DEEPINFRA_URL, {
      method: 'POST',
      headers: { Authorization: `Bearer ${env.DEEPINFRA_API_KEY}`, 'Content-Type': 'application/json' },
      body: JSON.stringify({
        model: env.MODEL,
        stream: true,
        temperature: 0.4,
        max_tokens: Math.min(Number(env.MAX_TOKENS) || 700, LIMITS.maxTokens),
        messages: [
          { role: 'system', content: `${SYSTEM}\n\nTask: ${TASKS[body.mode]}\n\n# Athlete data\n${body.context}` },
          ...body.messages,
        ],
      }),
    });
    if (!upstream.ok || !upstream.body) return json({ error: `coach service error (${upstream.status})` }, 502, cors);
    // Pass the server-sent events straight through as they arrive.
    return new Response(upstream.body, {
      headers: { ...cors, 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-store' },
    });
  },
};
