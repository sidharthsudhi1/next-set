import AxeBuilder from '@axe-core/playwright';
import { test, expect, open, settings, setUnits, makePlan, startSession, logSet } from './helpers.js';
import { CODE, fakeCoach } from './fake-server.js';

// The page's own fakes stand in for the service worker; a real one would
// take the app's requests past the fake server in WebKit.
test.use({ serviceWorkers: 'block' });

// The coach server's public VAPID key (RFC 8291's example sender key will do).
const KEY = 'BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8';
const PHONE = 'https://web.push.apple.com/phone-1';

const cors = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'GET, PUT, POST, DELETE',
  'Access-Control-Allow-Headers': 'content-type, x-coach-code',
};

/**
 * Stands in for the phone's notifications and push service. What the app
 * does lands in `window.__phone`: the key it subscribed with, unsubscribes,
 * permission requests and the notifications showing.
 */
async function fakePhone(page, { permission = 'default', answer = 'granted', supported = true } = {}) {
  await page.addInitScript(
    ({ permission, answer, supported, PHONE }) => {
      const log = (window.__phone = { key: null, unsubscribed: 0, asked: 0, notes: [] });
      if (!supported) {
        // Safari in a tab on an iPhone: neither notifications nor push.
        delete window.Notification;
        delete window.PushManager;
        return;
      }
      let perm = permission;
      let sub = null;
      window.PushManager = function PushManager() {};
      window.Notification = {
        get permission() {
          return perm;
        },
        requestPermission: async () => {
          log.asked++;
          perm = answer;
          return perm;
        },
      };
      const b64u = (buf) =>
        btoa(String.fromCharCode(...new Uint8Array(buf))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
      const pushManager = {
        getSubscription: async () => sub,
        subscribe: async ({ applicationServerKey }) => {
          log.key = b64u(applicationServerKey);
          sub = {
            endpoint: PHONE,
            options: { applicationServerKey: new Uint8Array(applicationServerKey).buffer },
            toJSON: () => ({
              endpoint: PHONE,
              expirationTime: null,
              keys: {
                p256dh: 'BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4',
                auth: 'BTBZMqHH6r4Tts7J_aSIgg',
              },
            }),
            unsubscribe: async () => {
              log.unsubscribed++;
              sub = null;
              return true;
            },
          };
          return sub;
        },
      };
      const reg = {
        pushManager,
        showNotification: async (title, options) => {
          log.notes = log.notes.filter((n) => n.tag !== options.tag);
          log.notes.push({ title, ...options });
        },
        getNotifications: async ({ tag } = {}) =>
          log.notes
            .filter((n) => !tag || n.tag === tag)
            .map((n) => ({ ...n, close: () => (log.notes = log.notes.filter((m) => m !== n)) })),
      };
      Object.defineProperty(navigator, 'serviceWorker', {
        configurable: true,
        value: { ready: Promise.resolve(reg), register: async () => reg, controller: null, addEventListener() {} },
      });
    },
    { permission, answer, supported, PHONE },
  );
}

/** Stands in for the coach server's /rest, recording each call. */
async function fakeRest(page, { status = 200 } = {}) {
  const calls = [];
  await page.route('**/rest', async (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill({ status: 204, headers: cors });
    calls.push({ method: req.method(), code: req.headers()['x-coach-code'], body: req.postData() ? req.postDataJSON() : null });
    if (req.method() !== 'GET') return route.fulfill({ status: 204, headers: cors });
    if (status !== 200) return route.fulfill({ status, headers: cors, contentType: 'application/json', body: '{"error":"no"}' });
    return route.fulfill({ status: 200, headers: cors, contentType: 'application/json', body: JSON.stringify({ key: KEY }) });
  });
  return calls;
}

/** A phone with the coach's access code saved and the fakes above. */
async function setup(page, { phone = {}, server = {}, code = true, plan = true } = {}) {
  await page.clock.install({ time: new Date('2026-12-01T10:00:00') });
  await fakePhone(page, phone);
  if (code) await page.addInitScript((c) => localStorage.setItem('gym-trainer-coach-code', c), CODE);
  await fakeCoach(page);
  const calls = await fakeRest(page, server);
  await open(page);
  if (plan) await makePlan(page);
  return calls;
}

const card = (page) => page.locator('section.rest-alerts');
const prompt = (page) => page.locator('section.rest-ask');
const phone = (page) => page.evaluate(() => window.__phone);
const sent = (calls) => calls.filter((c) => c.method !== 'GET');

async function turnOn(page) {
  await settings(page);
  await card(page).getByRole('button', { name: 'Turn on' }).click();
  await expect(card(page).getByRole('status')).toHaveText('On for this phone.');
  const sheet = page.getByRole('dialog', { name: 'Settings' });
  await sheet.getByRole('button', { name: 'Close' }).click();
  await expect(sheet).toBeHidden();
}

/** The phone locked, or another app in front: what the app sees. */
const hide = (page) =>
  page.evaluate(() => {
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => true });
    Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' });
    document.dispatchEvent(new Event('visibilitychange', { bubbles: true }));
  });
const show = (page) =>
  page.evaluate(() => {
    delete document.hidden;
    delete document.visibilityState;
    document.dispatchEvent(new Event('visibilitychange', { bubbles: true }));
  });

test('turning rest alerts on in Settings subscribes this phone with the server key; off unsubscribes', async ({ page }) => {
  const calls = await setup(page, { plan: false });
  await settings(page);
  await expect(card(page).getByRole('heading', { name: 'Rest alerts' })).toBeVisible();
  await card(page).getByRole('button', { name: 'Turn on' }).click();
  await expect(card(page).getByRole('status')).toHaveText('On for this phone.');
  expect((await phone(page)).key).toBe(KEY);
  expect(calls[0]).toEqual({ method: 'GET', code: CODE, body: null });
  expect(await page.evaluate(() => localStorage.getItem('gym-trainer-rest-alerts'))).toBe('on');
  await card(page).getByRole('button', { name: 'Turn off' }).click();
  await expect(card(page).getByRole('button', { name: 'Turn on' })).toBeVisible();
  expect((await phone(page)).unsubscribed).toBe(1);
  expect(await page.evaluate(() => localStorage.getItem('gym-trainer-rest-alerts'))).toBe('off');
});

test.describe('when alerts cannot be had', () => {
  // The server's 404 and 501 are what some of these check; the browser logs them.
  test.use({ allowedErrors: [/Failed to load resource: the server responded with a status of (404|501)/] });

  for (const [why, options, text] of [
    ['the phone has no push (Safari in a tab)', { phone: { supported: false } }, /Home Screen/],
    ['notifications are blocked', { phone: { permission: 'denied' } }, /Notifications are off for Next Set/],
    ['the server has no keys', { server: { status: 501 } }, /isn't set up for rest alerts yet/],
    ['the server is from before rest alerts', { server: { status: 404 } }, /isn't set up for rest alerts yet/],
    ['there is no access code', { code: false }, /access code/],
  ]) {
    test(`the Settings card says so when ${why}`, async ({ page }) => {
      await setup(page, { ...options, plan: false });
      await settings(page);
      await expect(card(page)).toContainText(text);
      await expect(card(page).getByRole('button', { name: 'Turn on' })).toHaveCount(0);
    });
  }
});

test('saying no to the permission request shows how to allow it later', async ({ page }) => {
  await setup(page, { phone: { answer: 'denied' }, plan: false });
  await settings(page);
  await card(page).getByRole('button', { name: 'Turn on' }).click();
  await expect(card(page)).toContainText(/Notifications are off for Next Set/);
  expect((await phone(page)).key).toBe(null);
});

test('with alerts on, a ticked set asks for an alert when the rest ends; ±15 s moves it; Skip rest cancels it', async ({ page }) => {
  const calls = await setup(page);
  await turnOn(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8 });
  await expect.poll(() => sent(calls).length).toBe(1);
  const put = sent(calls)[0];
  expect(put.method).toBe('PUT');
  expect(put.code).toBe(CODE);
  expect(put.body.seconds).toBe(120);
  expect(put.body.title).toBe('Rest over');
  // The same next set the Tag shows.
  await expect(page.locator('section.wk-tag .tag-sub')).toHaveText(`Next: ${put.body.body}`);
  expect(put.body.body).toMatch(/^Bench Press, set 2 of 3 · /);
  expect(put.body.subscription.endpoint).toBe(PHONE);
  expect(Object.keys(put.body.subscription.keys).sort()).toEqual(['auth', 'p256dh']);

  await page.getByRole('button', { name: '+15 s' }).click();
  await expect.poll(() => sent(calls).length).toBe(2);
  expect(sent(calls)[1].body.seconds).toBe(135);
  await page.getByRole('button', { name: '−15 s' }).click();
  await page.getByRole('button', { name: '−15 s' }).click();
  await expect.poll(() => sent(calls).length).toBe(4);
  expect(sent(calls)[3].body.seconds).toBe(105);

  await page.getByRole('button', { name: 'Skip rest' }).click();
  await expect.poll(() => sent(calls).length).toBe(5);
  expect(sent(calls)[4]).toEqual({ method: 'DELETE', code: CODE, body: null });
});

test('the alert line is in pounds for someone in pounds', async ({ page }) => {
  const calls = await setup(page);
  await turnOn(page);
  await settings(page);
  await setUnits(page, 'lb, in');
  await startSession(page, 'Upper A');
  await page.getByLabel('Weight in lb').nth(1).fill('135');
  await logSet(page, 0, { kg: 135, reps: 8, unit: 'lb' });
  await expect.poll(() => sent(calls).length).toBe(1);
  expect(sent(calls)[0].body.body).toMatch(/^Bench Press, set 2 of 3 · 135 lb × /);
});

test('the alert is cancelled when the app is on screen as the rest ends, and left to fire when it is not', async ({ page }) => {
  const calls = await setup(page);
  await turnOn(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8 });
  await expect.poll(() => sent(calls).length).toBe(1);
  // On screen 3 s before the end: the in-app beep will do, so no push.
  await page.clock.fastForward(117_500);
  await expect.poll(() => sent(calls).map((c) => c.method)).toEqual(['PUT', 'DELETE']);
  await page.clock.fastForward(6_000);
  await expect(page.locator('section.wk-tag h2')).toHaveText('Bench Press');

  await logSet(page, 1, { kg: 60, reps: 8 });
  await expect.poll(() => sent(calls).length).toBe(3);
  await hide(page);
  await page.clock.fastForward(125_000);
  await show(page);
  await expect(page.locator('section.wk-tag h2')).toHaveText('Bench Press');
  expect(sent(calls).map((c) => c.method)).toEqual(['PUT', 'DELETE', 'PUT']);
});

test('finishing the workout during a rest cancels the alert', async ({ page }) => {
  const calls = await setup(page);
  await turnOn(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8 });
  await expect.poll(() => sent(calls).length).toBe(1);
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await expect.poll(() => sent(calls).map((c) => c.method)).toEqual(['PUT', 'DELETE']);
});

test('with alerts never turned on, ticking a set sends nothing', async ({ page }) => {
  const calls = await setup(page);
  await startSession(page, 'Upper A');
  await prompt(page).getByRole('button', { name: 'Not now' }).click();
  await logSet(page, 0, { kg: 60, reps: 8 });
  await page.getByRole('button', { name: 'Skip rest' }).click();
  await page.clock.fastForward(1_000);
  expect(sent(calls)).toEqual([]);
});

test.describe('across a reload', () => {
  // A backup cut off by the reload logs an error in WebKit.
  test.use({ allowedErrors: [/Failed to load resource|Fetch API cannot load|access control checks/] });

  test('the first workout asks once; Not now puts it away for good, Settings can still turn alerts on', async ({ page }) => {
  await setup(page);
  await startSession(page, 'Upper A');
  await expect(prompt(page)).toContainText('Get an alert on your lock screen when a rest ends?');
  await prompt(page).getByRole('button', { name: 'Not now' }).click();
  await expect(prompt(page)).toHaveCount(0);
  expect((await phone(page)).asked).toBe(0);
  await page.reload();
  await expect(page.locator('main.workout')).toBeVisible();
  await expect(prompt(page)).toHaveCount(0);
  await page.getByRole('button', { name: 'Minimise workout' }).click();
  await settings(page);
  await expect(card(page).getByRole('button', { name: 'Turn on' })).toBeVisible();
  });
});

test('turning alerts on from the prompt during a rest sets the alert for that rest', async ({ page }) => {
  const calls = await setup(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8 });
  await prompt(page).getByRole('button', { name: 'Turn on' }).click();
  await expect(prompt(page)).toHaveCount(0);
  expect((await phone(page)).key).toBe(KEY);
  await expect.poll(() => sent(calls).length).toBe(1);
  expect(sent(calls)[0].body.seconds).toBeGreaterThan(100);
  expect(sent(calls)[0].body.seconds).toBeLessThanOrEqual(120);
});

test('the prompt does not show when the phone cannot get alerts', async ({ page }) => {
  await setup(page, { phone: { supported: false } });
  await startSession(page, 'Upper A');
  await expect(page.locator('section.wk-tag h2')).toHaveText('Bench Press');
  await expect(prompt(page)).toHaveCount(0);
});

test('on Android, a quiet notification shows the next set or the rest for the whole workout', async ({ page }, info) => {
  test.skip(info.project.name !== 'android-chromium', 'Android only');
  await setup(page);
  await turnOn(page);
  await startSession(page, 'Upper A');
  const notes = async () => (await phone(page)).notes.map((n) => [n.title, n.body, n.tag, n.silent]);
  await expect.poll(notes).toEqual([['Up next', expect.stringMatching(/^Bench Press, set 1 of 3 · /), 'workout', true]]);
  await logSet(page, 0, { kg: 60, reps: 8 });
  await expect.poll(notes).toEqual([[expect.stringMatching(/^Rest until \d{1,2}:\d\d/), expect.stringMatching(/^Bench Press, set 2 of 3 · /), 'workout', true]]);
  await page.getByRole('button', { name: 'Skip rest' }).click();
  await expect.poll(notes).toEqual([['Up next', expect.stringMatching(/^Bench Press, set 2 of 3 · /), 'workout', true]]);
  // The phone's own clear-all, then back to the app: the panel comes back.
  await page.evaluate(() => (window.__phone.notes = []));
  await hide(page);
  await show(page);
  await expect.poll(notes).toEqual([['Up next', expect.stringMatching(/^Bench Press, set 2 of 3 · /), 'workout', true]]);
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await expect.poll(notes).toEqual([]);
});

test('on iPhone, no workout notification shows, and opening the app clears the last alert', async ({ page }, info) => {
  test.skip(info.project.name !== 'iphone-webkit', 'iPhone only');
  await setup(page);
  await turnOn(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8 });
  await expect(page.locator('section.wk-tag h2')).toHaveText('Rest');
  expect((await phone(page)).notes).toEqual([]);
  // A rest alert arrived while the phone was locked.
  await hide(page);
  await page.evaluate(() => window.__phone.notes.push({ title: 'Rest over', body: 'Bench Press', tag: 'workout' }));
  await show(page);
  await expect.poll(async () => (await phone(page)).notes).toEqual([]);
});

for (const scheme of ['light', 'dark']) {
  test(`rest alerts pass the accessibility scan in ${scheme} mode`, async ({ page }, info) => {
    test.skip(info.project.name !== 'android-chromium', 'axe scan runs once, in Chromium');
    await page.emulateMedia({ colorScheme: scheme });
    await setup(page);
    const scan = async () =>
      (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze()).violations.map(
        (v) => `${v.id} on ${v.nodes.map((n) => n.target.join(' ')).join(' | ')}`,
      );
    await settings(page);
    expect(await scan()).toEqual([]);
    await page.getByRole('dialog', { name: 'Settings' }).getByRole('button', { name: 'Close' }).click();
    await expect(page.getByRole('dialog', { name: 'Settings' })).toBeHidden();
    await startSession(page, 'Upper A');
    await expect(prompt(page)).toBeVisible();
    expect(await scan()).toEqual([]);
  });
}

test.describe('the service worker', () => {
  test.use({ serviceWorkers: 'allow' });

  test('shows each pushed alert at once, replacing the last', async ({ page, context, baseURL }, info) => {
    test.skip(info.project.name !== 'android-chromium', "Chromium's DevTools can deliver a test push");
    await page.goto('/');
    await page.evaluate(() => navigator.serviceWorker.ready);
    const sw = context.serviceWorkers()[0] ?? (await context.waitForEvent('serviceworker'));
    // Headless Chromium never grants notifications, so the worker's
    // notification tray is a stand-in; the push itself is real.
    await sw.evaluate(() => {
      const tray = (self.__tray = []);
      self.registration.showNotification = async (title, options) => void tray.push({ title, ...options });
      self.registration.getNotifications = async ({ tag } = {}) =>
        tray
          .filter((n) => n.tag === tag)
          .map((n) => ({ close: () => tray.splice(tray.indexOf(n), 1) }));
    });
    const cdp = await context.newCDPSession(page);
    const registration = new Promise((resolve) =>
      cdp.on('ServiceWorker.workerRegistrationUpdated', ({ registrations }) => {
        const r = registrations.find((r) => !r.isDeleted);
        if (r) resolve(r.registrationId);
      }),
    );
    await cdp.send('ServiceWorker.enable');
    const registrationId = await registration;
    const push = (data) => cdp.send('ServiceWorker.deliverPushMessage', { origin: new URL(baseURL).origin, registrationId, data });
    const tray = () => sw.evaluate(() => self.__tray.map((n) => [n.title, n.body, n.tag, n.renotify, n.icon]));
    const icon = new URL('icons/icon-192.png', baseURL).href;

    await push(JSON.stringify({ title: 'Rest over', body: 'Bench Press, set 2 of 3 · 60 kg × 8' }));
    await expect.poll(tray).toEqual([['Rest over', 'Bench Press, set 2 of 3 · 60 kg × 8', 'workout', true, icon]]);
    await push(JSON.stringify({ title: 'Rest over', body: 'Bench Press, set 3 of 3 · 60 kg × 8' }));
    await expect.poll(tray).toEqual([['Rest over', 'Bench Press, set 3 of 3 · 60 kg × 8', 'workout', true, icon]]);
    // Something unreadable still shows an alert, or an iPhone would take the permission back.
    await push('not json');
    await expect.poll(tray).toEqual([['Rest over', '', 'workout', true, icon]]);
  });
});
