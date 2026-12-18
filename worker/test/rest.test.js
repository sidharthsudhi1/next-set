import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import worker from '../src/index.js';
import { RestAlarm } from '../src/rest.js';

const SITE = 'https://sidharthsudhi1.github.io';
// RFC 8291's example keys: the receiver's as the phone, the sender's as VAPID.
const PHONE = {
  p256dh: 'BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4',
  auth: 'BTBZMqHH6r4Tts7J_aSIgg',
};
const VAPID_PUBLIC_KEY = 'BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8';
const VAPID_PRIVATE_KEY = 'yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw';

const subscription = { endpoint: 'https://web.push.apple.com/QGuQyavXutnMH9', keys: PHONE };
const alert = { subscription, seconds: 90, title: 'Rest over', body: 'Bench Press, set 2 of 3 · 60 kg × 8' };

/** A Durable Object's storage held in memory, alarm included. */
const storage = () => {
  const map = new Map();
  return {
    map,
    alarm: null,
    get: async (k) => map.get(k),
    put: async (k, v) => void map.set(k, v),
    delete: async (k) => map.delete(k),
    getAlarm: async function () {
      return this.alarm;
    },
    setAlarm: async function (t) {
      this.alarm = t;
    },
    deleteAlarm: async function () {
      this.alarm = null;
    },
  };
};

let pushes;
let status;
let e;
let alarm;
beforeEach(() => {
  pushes = [];
  status = 201;
  globalThis.fetch = async (req) => {
    pushes.push(req);
    return new Response(null, { status });
  };
  e = {
    ALLOWED_ORIGINS: SITE,
    COACH_CODE: 'squat-2026',
    LIMITER: { limit: async () => ({ success: false }) },
    VAPID_PUBLIC_KEY,
    VAPID_PRIVATE_KEY,
    VAPID_SUBJECT: 'https://sidharthsudhi1.github.io/next-set/',
  };
  const ctx = { storage: storage() };
  alarm = new RestAlarm(ctx, e);
  alarm.storage = ctx.storage;
  e.REST = {
    idFromName: (name) => name,
    get: () => ({ fetch: (url, init) => alarm.fetch(new Request(url, init)) }),
  };
});

const call = (method, body, { code = 'squat-2026' } = {}) => {
  const headers = { Origin: SITE, 'Content-Type': 'application/json' };
  if (code !== null) headers['X-Coach-Code'] = code;
  const init = { method, headers };
  if (body !== undefined) init.body = typeof body === 'string' ? body : JSON.stringify(body);
  return worker.fetch(new Request('https://coach.example.workers.dev/rest', init), e);
};

test('GET /rest gives the public key the phone subscribes with', async () => {
  const res = await call('GET');
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { key: VAPID_PUBLIC_KEY });
});

test('rest alerts need the access code', async () => {
  assert.equal((await call('GET', undefined, { code: 'wrong' })).status, 401);
  assert.equal((await call('PUT', alert, { code: null })).status, 401);
  assert.equal((await call('DELETE', undefined, { code: 'wrong' })).status, 401);
  assert.equal(alarm.storage.alarm, null);
});

test('a server without the keys or the timer says rest alerts are not set up', async () => {
  for (const missing of ['REST', 'VAPID_PUBLIC_KEY', 'VAPID_PRIVATE_KEY']) {
    const saved = e[missing];
    delete e[missing];
    const res = await call('GET');
    assert.equal(res.status, 501, missing);
    assert.match((await res.json()).error, /not set up/);
    e[missing] = saved;
  }
});

test('PUT /rest sets the alarm for the end of the rest and keeps the alert until then', async () => {
  const before = Date.now();
  const res = await call('PUT', alert);
  assert.equal(res.status, 204);
  assert.ok(alarm.storage.alarm >= before + 90_000 && alarm.storage.alarm <= Date.now() + 90_000);
  assert.deepEqual(alarm.storage.map.get('alert'), { subscription, title: alert.title, body: alert.body });
  assert.equal(pushes.length, 0, 'nothing is sent before the rest ends');
});

test('a second PUT replaces the first: a new set, or a rest made longer', async () => {
  await call('PUT', alert);
  const before = Date.now();
  await call('PUT', { ...alert, seconds: 30, body: 'Bench Press, set 3 of 3 · 60 kg × 8' });
  assert.ok(alarm.storage.alarm >= before + 30_000 && alarm.storage.alarm <= Date.now() + 30_000);
  assert.equal(alarm.storage.map.get('alert').body, 'Bench Press, set 3 of 3 · 60 kg × 8');
});

test('DELETE /rest cancels the alert', async () => {
  await call('PUT', alert);
  assert.equal((await call('DELETE')).status, 204);
  assert.equal(alarm.storage.alarm, null);
  assert.equal(alarm.storage.map.has('alert'), false);
  await alarm.alarm();
  assert.equal(pushes.length, 0);
});

test('when the alarm goes off, one push goes to the phone and the alert is forgotten', async () => {
  await call('PUT', alert);
  await alarm.alarm();
  assert.equal(pushes.length, 1);
  const req = pushes[0];
  assert.equal(req.url, subscription.endpoint);
  assert.equal(req.method, 'POST');
  assert.match(req.headers.get('Authorization'), /^vapid t=/);
  assert.equal(alarm.storage.map.has('alert'), false);
  await alarm.alarm();
  assert.equal(pushes.length, 1, 'a repeated alarm sends nothing more');
});

test('a push the service turns down is logged with its status, not retried', async () => {
  status = 410;
  const logged = [];
  const log = console.log;
  console.log = (...args) => logged.push(args.join(' '));
  try {
    await call('PUT', alert);
    await alarm.alarm();
  } finally {
    console.log = log;
  }
  assert.equal(pushes.length, 1);
  assert.deepEqual(logged, ['rest alert: push service answered 410']);
});

test('PUT /rest turns down what it cannot or should not send', async () => {
  const bad = [
    ['not json', 'request is not JSON'],
    [{ ...alert, seconds: 0 }, 'bad seconds'],
    [{ ...alert, seconds: 901 }, 'bad seconds'],
    [{ ...alert, seconds: 1.5 }, 'bad seconds'],
    [{ ...alert, title: 'x'.repeat(61) }, 'bad title'],
    [{ ...alert, body: 'x'.repeat(201) }, 'bad body'],
    [{ ...alert, body: 7 }, 'bad body'],
    [{ ...alert, subscription: { ...subscription, endpoint: 'http://web.push.apple.com/x' } }, 'push address not allowed'],
    [{ ...alert, subscription: { ...subscription, endpoint: 'https://evil.example/x' } }, 'push address not allowed'],
    [{ ...alert, subscription: { ...subscription, endpoint: 'https://web.push.apple.com.evil.example/x' } }, 'push address not allowed'],
    [{ ...alert, subscription: { ...subscription, endpoint: 'not a url' } }, 'push address not allowed'],
    [{ ...alert, subscription: { ...subscription, keys: { ...PHONE, p256dh: 'AAAA' } } }, 'bad subscription keys'],
    [{ ...alert, subscription: { ...subscription, keys: { ...PHONE, auth: '!!' } } }, 'bad subscription keys'],
    [{ ...alert, subscription: { endpoint: subscription.endpoint } }, 'bad subscription keys'],
    ['{"seconds":90,"title":"' + 'x'.repeat(5000) + '"}', 'request too large'],
  ];
  for (const [body, error] of bad) {
    const res = await call('PUT', body);
    assert.equal(res.status, 400, JSON.stringify(body).slice(0, 80));
    assert.deepEqual(await res.json(), { error });
  }
  assert.equal(alarm.storage.alarm, null);
});

test('the push services of Apple, Google, Mozilla and Microsoft are allowed', async () => {
  for (const endpoint of [
    'https://web.push.apple.com/abc',
    'https://fcm.googleapis.com/fcm/send/abc',
    'https://updates.push.services.mozilla.com/wpush/v2/abc',
    'https://wns2-par02p.notify.windows.com/w/?token=abc',
  ]) {
    const res = await call('PUT', { ...alert, subscription: { ...subscription, endpoint } });
    assert.equal(res.status, 204, endpoint);
  }
});

test('rest alerts spend no model tokens, so the coach limit does not apply', async () => {
  // The limiter in this test turns everything down.
  assert.equal((await call('PUT', alert)).status, 204);
});

test('the browser may send DELETE', async () => {
  const res = await worker.fetch(
    new Request('https://coach.example.workers.dev/rest', { method: 'OPTIONS', headers: { Origin: SITE } }),
    e,
  );
  assert.match(res.headers.get('Access-Control-Allow-Methods'), /DELETE/);
});
