import { expect, tab } from './helpers.js';

export const CODE = 'squat-2026';

/** A streamed reply in the format the proxy passes through from DeepInfra. */
export const sse = (...pieces) =>
  pieces.map((p) => `data: ${JSON.stringify({ choices: [{ delta: { content: p } }] })}\n\n`).join('') + 'data: [DONE]\n\n';

const cors = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'GET, PUT, POST, DELETE',
  'Access-Control-Allow-Headers': 'content-type, x-coach-code',
};

/**
 * Stands in for the coach server. /coach answers with `reply(n)` for the nth
 * question and records it in the returned array; /memory answers with
 * `notes(n, body)` (default: the notes unchanged) into `calls.memory`; /sync
 * keeps the backup in `store.box`, which two pages can share like one server.
 * /agent answers the nth call with `agent(n, body)`, which may wait (a
 * promise), into `calls.agent`. Without `agent` it answers 404, as a Worker
 * from before /agent does, so the app uses /coach and /memory.
 */
export async function fakeCoach(page, reply = () => ({ body: sse('Good ', 'work.') }), options = {}) {
  const { notes = (_, body) => body.notes, store = { box: null }, sync = () => null, agent = null } = options;
  const calls = [];
  calls.memory = [];
  calls.sync = [];
  calls.agent = [];
  calls.store = store;
  await page.route('**/agent', async (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill({ status: 204, headers: cors });
    calls.agent.push({ headers: req.headers(), body: req.postDataJSON() });
    if (!agent) return route.fulfill({ status: 404, headers: cors, contentType: 'application/json', body: '{"error":"not found"}' });
    // A call the test didn't script fails, so the test does too.
    const r = (await agent(calls.agent.length, req.postDataJSON())) ?? { status: 500 };
    // No answer: the request stays open until the app gives up on it.
    if (r.hang) return;
    if (r.abort) return route.abort('internetdisconnected');
    if (r.status) {
      return route.fulfill({ status: r.status, headers: cors, contentType: 'application/json', body: '{"error":"no"}' });
    }
    return route.fulfill({ status: 200, headers: cors, contentType: 'application/json', body: JSON.stringify(r.json) });
  });
  await page.route('**/coach', async (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill({ status: 204, headers: cors });
    calls.push({ headers: req.headers(), body: req.postDataJSON() });
    const r = reply(calls.length) ?? {};
    if (r.abort) return route.abort('internetdisconnected');
    if (r.status) {
      return route.fulfill({ status: r.status, headers: cors, contentType: 'application/json', body: '{"error":"no"}' });
    }
    return route.fulfill({ status: 200, headers: cors, contentType: 'text/event-stream', body: r.body ?? sse('Good ', 'work.') });
  });
  await page.route('**/memory', async (route) => {
    const body = route.request().postDataJSON();
    calls.memory.push(body);
    return route.fulfill({ status: 200, headers: cors, contentType: 'application/json', body: JSON.stringify({ notes: notes(calls.memory.length, body) }) });
  });
  // Rest alerts: the server's key, so the app can offer them (rest-alerts.spec.js tests them).
  await page.route('**/rest', (route) =>
    route.request().method() === 'GET'
      ? route.fulfill({ status: 200, headers: cors, contentType: 'application/json', body: '{"key":"BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8"}' })
      : route.fulfill({ status: 204, headers: cors }),
  );
  await page.route('**/sync', async (route) => {
    const req = route.request();
    calls.sync.push({ method: req.method(), code: req.headers()['x-coach-code'] });
    const r = sync(calls.sync.length);
    if (r?.abort) return route.abort('internetdisconnected');
    if (r?.status) return route.fulfill({ status: r.status, headers: cors, contentType: 'application/json', body: '{"error":"no"}' });
    if (req.method() === 'PUT') {
      store.box = req.postData();
      return route.fulfill({ status: 204, headers: cors });
    }
    if (store.box === null) return route.fulfill({ status: 204, headers: cors });
    return route.fulfill({ status: 200, headers: cors, contentType: 'application/json', body: store.box });
  });
  return calls;
}

/** /agent answers in the Worker's shapes (docs/agentic-coach-plan.md, 4.1). */
export const agentRoute = (intent) => ({ json: { intent, fallback: false } });
export const agentText = (content) => ({ json: { content, tool_calls: [], usage: {} } });
export const agentTool = (name, args) => ({
  json: { content: null, tool_calls: [{ id: `call-${name}`, type: 'function', function: { name, arguments: JSON.stringify(args) } }], usage: {} },
});
export const agentPass = { json: { verdict: 'pass', problems: [], fallback: false } };

export async function saveCode(page, code = CODE) {
  await tab(page, 'Coach');
  await page.getByLabel('Access code').fill(code);
  await page.getByRole('button', { name: 'Save code' }).click();
  await expect(page.getByRole('heading', { name: 'Coach', exact: true })).toBeVisible();
}

/** From the Coach tab's desk to the chat. */
export async function openChat(page) {
  await page.locator('section.last').getByRole('button', { name: 'Open chat' }).click();
  await expect(page.getByRole('heading', { name: 'Chat', exact: true })).toBeVisible();
}

export async function ask(page, question) {
  await page.getByLabel('Your question').fill(question);
  await page.getByRole('button', { name: 'Send' }).click();
}
