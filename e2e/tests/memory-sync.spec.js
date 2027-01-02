import AxeBuilder from '@axe-core/playwright';
import { test, expect, open, tab, settings, setUnits, makePlan, startSession, logSet, stored } from './helpers.js';
import { CODE, fakeCoach, saveCode, ask, openChat } from './fake-server.js';

// Routed requests skip the service worker (see coach.spec.js).
test.use({ serviceWorkers: 'block' });
// These tests use the older /coach path: the fake answers /agent with 404, as
// a Worker from before /agent does, and the browser logs that.
test.use({ allowedErrors: [/status of 404/] });

const KNEE = 'Left knee sore on deep squats (6 Dec)';

/** A second phone: a fresh browser context with this project's device. */
async function newPhone(browser) {
  const { baseURL, viewport, userAgent, deviceScaleFactor, isMobile, hasTouch } = test.info().project.use;
  const context = await browser.newContext({ baseURL, viewport, userAgent, deviceScaleFactor, isMobile, hasTouch, serviceWorkers: 'block' });
  return context.newPage();
}

async function saveCodeInSettings(page, code = CODE) {
  await settings(page);
  await page.getByLabel('Access code').fill(code);
  await page.getByRole('button', { name: 'Save code' }).click();
}

async function logWorkout(page, session, kg) {
  await startSession(page, session);
  await logSet(page, 0, { kg, reps: 8, rir: 2 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await page.getByRole('button', { name: 'Done' }).click();
}

test('the coach saves notes after a chat, reads them next time, and forgets on request', async ({ page }) => {
  const calls = await fakeCoach(page, undefined, { notes: (n, body) => (n === 1 ? [KNEE] : body.notes) });
  await open(page);
  await makePlan(page);
  await saveCode(page);
  await ask(page, 'My left knee hurts on deep squats.');
  await expect(page.locator('.bubble.coach')).toHaveText('Good work.');
  await expect.poll(() => calls.memory.length).toBe(1);
  expect(calls.memory[0].notes).toEqual([]);
  expect(calls.memory[0].exchange).toEqual([
    { role: 'user', content: 'My left knee hurts on deep squats.' },
    { role: 'assistant', content: 'Good work.' },
  ]);

  await settings(page);
  await expect(page.locator('ul.notes li')).toHaveCount(1);
  await expect(page.locator('ul.notes')).toContainText(KNEE);

  await tab(page, 'Coach');
  await ask(page, 'What should I do on leg day?');
  await expect(page.locator('.bubble.coach:not(.thinking)')).toHaveCount(2);
  expect(calls[1].body.context).toContain(`## Coach notes from earlier chats`);
  expect(calls[1].body.context).toContain(`- ${KNEE}`);
  await expect.poll(() => calls.memory.length).toBe(2);
  expect(calls.memory[1].notes).toEqual([KNEE]);

  await settings(page);
  await page.getByRole('button', { name: `Forget: ${KNEE}` }).click();
  await expect(page.locator('ul.notes li')).toHaveCount(0);
  await expect(page.getByText('No notes yet.', { exact: false })).toBeVisible();
  await tab(page, 'Coach');
  await ask(page, 'And now?');
  await expect(page.locator('.bubble.coach:not(.thinking)')).toHaveCount(3);
  expect(calls[2].body.context).not.toContain(KNEE);
});

test('the chat survives a reload and still goes out as history', async ({ page }) => {
  const calls = await fakeCoach(page);
  await open(page);
  await saveCode(page);
  await ask(page, 'Why 3 sets?');
  await expect(page.locator('.bubble.coach')).toHaveText('Good work.');
  await page.reload();
  await tab(page, 'Coach');
  await openChat(page);
  await expect(page.locator('.bubble.user')).toHaveText('Why 3 sets?');
  await expect(page.locator('.bubble.coach')).toHaveText('Good work.');
  await ask(page, 'And squats?');
  await expect(page.locator('.bubble.coach:not(.thinking)')).toHaveCount(2);
  expect(calls[1].body.messages.map((m) => m.role)).toEqual(['user', 'assistant', 'user']);
  // The streaming reply shows before it is saved, so wait for the save.
  await expect.poll(async () => (await stored(page)).coach.chat.map((m) => m.from)).toEqual(['athlete', 'coach', 'athlete', 'coach']);
  const saved = (await stored(page)).coach.chat;
  expect(new Set(saved.map((m) => m.id)).size).toBe(4);
});

test('saving the code backs up encrypted, and a new phone restores everything', async ({ page, browser }) => {
  const store = { box: null };
  await fakeCoach(page, undefined, { store });
  await open(page);
  await makePlan(page);
  await logWorkout(page, 'Upper A', 60);
  await saveCode(page);
  await expect.poll(() => store.box).not.toBeNull();
  const box = JSON.parse(store.box);
  expect(Object.keys(box).sort()).toEqual(['data', 'iv', 'salt', 'v', 'z']);
  expect(box.v).toBe(1);
  // The server never sees the training data.
  for (const plain of ['Upper A', 'bench-press', 'weight_kg', 'Bench']) expect(store.box).not.toContain(plain);
  await settings(page);
  await expect(page.locator('.sync-status')).toHaveText(/^Backed up today at \d\d:\d\d\.$/);

  const phone = await newPhone(browser);
  const calls = await fakeCoach(phone, undefined, { store });
  await open(phone);
  await saveCodeInSettings(phone);
  await expect(phone.locator('.sync-status')).toHaveText(/^Backed up today at/);
  expect(calls.sync.every((c) => c.code === CODE)).toBe(true);
  const restored = await stored(phone);
  expect(restored.logs.map((w) => w.session_name)).toEqual(['Upper A']);
  expect(restored.plan.sessions.map((s) => s.name)).toEqual(['Upper A', 'Lower A', 'Upper B', 'Lower B']);
  await tab(phone, 'Today');
  await expect(phone.locator('section.next h2')).toContainText('Lower A');
  await phone.context().close();
});

for (const [what, pick] of [
  ['picking a unit', async (phone) => {
    await settings(phone);
    await setUnits(phone, 'lb, in');
  }],
  ['picking a sex', async (phone) => {
    await tab(phone, 'Progress');
    await phone.getByRole('group', { name: 'Progress views' }).getByRole('button', { name: 'Body' }).click();
    await phone.getByLabel('Sex').selectOption('Female');
    await settings(phone);
  }],
  ['exporting a backup', async (phone) => {
    await settings(phone);
    await Promise.all([phone.waitForEvent('download'), phone.getByRole('button', { name: 'Export backup' }).click()]);
  }],
]) {
  test(`${what} on a new phone before connecting does not wipe the plan`, async ({ page, browser }) => {
    const store = { box: null };
    await fakeCoach(page, undefined, { store });
    await open(page);
    await makePlan(page, { days: 3 });
    await saveCode(page);
    await expect.poll(() => store.box).not.toBeNull();

    const phone = await newPhone(browser);
    await fakeCoach(phone, undefined, { store });
    await open(phone);
    await pick(phone);
    await phone.getByLabel('Access code').fill(CODE);
    await phone.getByRole('button', { name: 'Save code' }).click();
    await expect(phone.locator('.sync-status')).toHaveText(/^Backed up today at/);
    expect((await stored(phone)).plan?.sessions).toHaveLength(3);

    await settings(page);
    await page.getByRole('button', { name: 'Back up now' }).click();
    await expect(page.locator('.sync-status')).toHaveText(/^Backed up today at/);
    expect((await stored(page)).plan?.sessions).toHaveLength(3);
    await phone.context().close();
  });
}

test('two phones used apart keep both workouts after syncing', async ({ page, browser }) => {
  const store = { box: null };
  await fakeCoach(page, undefined, { store });
  await open(page);
  await makePlan(page);
  await logWorkout(page, 'Upper A', 60);
  await saveCode(page);
  await expect.poll(() => store.box).not.toBeNull();

  // The second phone logs its own workout before it is connected.
  const phone = await newPhone(browser);
  await fakeCoach(phone, undefined, { store });
  await open(phone);
  await makePlan(phone);
  await logWorkout(phone, 'Upper A', 70);
  await saveCodeInSettings(phone);
  await expect(phone.locator('.sync-status')).toHaveText(/^Backed up today at/);
  expect((await stored(phone)).logs).toHaveLength(2);

  await settings(page);
  await page.getByRole('button', { name: 'Back up now' }).click();
  await expect.poll(async () => (await stored(page)).logs.length).toBe(2);
  const kgs = (await stored(page)).logs.map((w) => w.exercises[0].sets[0].weight_kg).sort();
  expect(kgs).toEqual([60, 70]);
  await phone.context().close();
});

test('a backup made with another code is left alone', async ({ page, browser }) => {
  const store = { box: null };
  await fakeCoach(page, undefined, { store });
  await open(page);
  await makePlan(page);
  await saveCode(page);
  await expect.poll(() => store.box).not.toBeNull();
  const before = store.box;

  const phone = await newPhone(browser);
  await fakeCoach(phone, undefined, { store });
  await open(phone);
  await saveCodeInSettings(phone, 'a-different-code');
  await expect(phone.locator('.sync-status')).toHaveText(
    "This backup was made with a different access code, so it can't be opened here.",
  );
  expect(store.box).toBe(before);
  await phone.context().close();
});

test.describe('server trouble', () => {
  test.use({ allowedErrors: [/Failed to load resource|Fetch API cannot load/] });

  test('offline and server errors say what happened and keep the data here', async ({ page }) => {
    const answers = [{ abort: true }, { status: 501 }, { status: 401 }];
    await fakeCoach(page, undefined, { sync: (n) => answers[n - 1] });
    await open(page);
    await makePlan(page);
    await saveCode(page);
    await settings(page);
    const status = page.locator('.sync-status');
    await expect(status).toHaveText("Offline. Your data is safe on this phone and backs up when you're online.");
    await page.getByRole('button', { name: 'Back up now' }).click();
    await expect(status).toHaveText("Cloud backup isn't set up on your coach server yet.");
    await page.getByRole('button', { name: 'Back up now' }).click();
    await expect(status).toHaveText('The access code was not accepted. Forget it in the Coach tab and enter it again.');
    expect((await stored(page)).plan).not.toBeNull();
  });
});

test.describe('accessibility (Chromium)', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'axe scan runs once, in Chromium');

  test('settings with cloud backup and notes pass axe', async ({ page }) => {
    await fakeCoach(page, undefined, { notes: () => [KNEE, 'Trains before work'] });
    await open(page);
    await settings(page);
    const scan = async () =>
      (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze()).violations.map(
        (v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).slice(0, 3).join(' | ')}`,
      );
    expect(await scan(), 'before the code').toEqual([]);
    await tab(page, 'Coach');
    await saveCode(page);
    await ask(page, 'hello');
    await expect(page.locator('.bubble.coach')).toHaveText('Good work.');
    await settings(page);
    await expect(page.locator('ul.notes li')).toHaveCount(2);
    await expect(page.locator('.sync-status')).toHaveText(/^Backed up/);
    expect(await scan(), 'with notes and status').toEqual([]);
  });
});
