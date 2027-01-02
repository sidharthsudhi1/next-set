import { test, expect, open, tab, settings, makePlan, startSession, logSet, stored } from './helpers.js';
import { CODE, fakeCoach, saveCode } from './fake-server.js';

// Routed requests skip the service worker (see coach.spec.js).
test.use({ serviceWorkers: 'block' });

const CODE_KEY = 'gym-trainer-coach-code';

async function logWorkout(page) {
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8, rir: 2 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await page.getByRole('button', { name: 'Done' }).click();
}

/** Opens Settings and the reset confirmation. */
async function askReset(page) {
  await settings(page);
  await page.getByRole('button', { name: 'Reset all data' }).click();
}

/** The cloud copy, decrypted the way the app does it. */
const openBox = (page, box) =>
  page.evaluate(async ([code, sealed]) => JSON.parse(await gtVault.open(code, sealed)), [CODE, box]);

test('reset deletes everything on this phone and starts again at the plan', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await logWorkout(page);

  await askReset(page);
  await expect(page.getByLabel('Also delete the cloud backup')).toHaveCount(0);
  await page.getByRole('button', { name: 'Cancel' }).click();
  expect((await stored(page)).logs).toHaveLength(1);

  await page.getByRole('button', { name: 'Reset all data' }).click();
  await page.getByRole('button', { name: 'Delete everything' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Everything is deleted.' })).toBeVisible();
  const data = await stored(page);
  expect(data.plan).toBeNull();
  expect(data.logs).toEqual([]);

  await page.getByRole('button', { name: 'Close' }).click();
  await expect(page.locator('section.plan-tag .tag')).toContainText('Your plan');
  await page.reload();
  await expect(page.locator('section.plan-tag .tag')).toContainText('Your plan');
  expect((await stored(page)).logs).toEqual([]);
});

test.describe('with cloud backup', () => {
  // A sync cut off by a reload, or by the fake network failure, logs an error.
  test.use({ allowedErrors: [/Failed to load resource|Fetch API cannot load|access control checks/] });

  test('reset empties the cloud copy too, so nothing comes back', async ({ page }) => {
    const calls = await fakeCoach(page);
    await open(page);
    await makePlan(page);
    await saveCode(page);
    await logWorkout(page);
    await settings(page);
    await page.getByRole('button', { name: 'Back up now' }).click();
    await expect.poll(async () => calls.store.box && (await openBox(page, calls.store.box)).logs.length).toBe(1);

    await page.getByRole('button', { name: 'Reset all data' }).click();
    await expect(page.getByLabel('Also delete the cloud backup')).toBeChecked();
    await page.getByRole('button', { name: 'Delete everything' }).click();
    await expect(page.getByRole('status').filter({ hasText: 'Everything is deleted.' })).toBeVisible();
    const cloud = await openBox(page, calls.store.box);
    expect(cloud.plan).toBeNull();
    expect(cloud.logs).toEqual([]);
    expect((await stored(page)).logs).toEqual([]);
    expect(await page.evaluate((k) => localStorage.getItem(k), CODE_KEY)).toBe(CODE);

    // The next start syncs with the emptied copy and stays empty.
    const before = calls.sync.length;
    await page.reload();
    await expect.poll(() => calls.sync.length).toBeGreaterThan(before);
    await settings(page);
    await expect(page.locator('.sync-status')).toHaveText(/^Backed up/);
    expect((await stored(page)).logs).toEqual([]);
    expect((await stored(page)).plan).toBeNull();
  });

  test('unticked, the cloud copy stays and this phone forgets the code', async ({ page }) => {
    const calls = await fakeCoach(page);
    await open(page);
    await makePlan(page);
    await saveCode(page);
    await logWorkout(page);
    await settings(page);
    await page.getByRole('button', { name: 'Back up now' }).click();
    await expect.poll(async () => calls.store.box && (await openBox(page, calls.store.box)).logs.length).toBe(1);
    const box = calls.store.box;

    await page.getByRole('button', { name: 'Reset all data' }).click();
    await page.getByLabel('Also delete the cloud backup').uncheck();
    await expect(page.getByText('The cloud copy stays.', { exact: false })).toBeVisible();
    const syncs = calls.sync.length;
    await page.getByRole('button', { name: 'Delete everything' }).click();
    await expect(page.getByRole('status').filter({ hasText: 'Everything is deleted.' })).toBeVisible();
    expect((await stored(page)).logs).toEqual([]);
    expect(await page.evaluate((k) => localStorage.getItem(k), CODE_KEY)).toBeNull();
    await expect(page.getByLabel('Access code')).toBeVisible();

    await page.reload();
    await tab(page, 'Program');
    expect((await stored(page)).logs).toEqual([]);
    expect(calls.sync.length).toBe(syncs);
    expect(calls.store.box).toBe(box);
  });

  test('entering the code again after an unticked reset brings everything back', async ({ page }) => {
    const calls = await fakeCoach(page);
    await open(page);
    await makePlan(page);
    await saveCode(page);
    await logWorkout(page);
    await settings(page);
    await page.getByRole('button', { name: 'Back up now' }).click();
    await expect.poll(async () => calls.store.box && (await openBox(page, calls.store.box)).logs.length).toBe(1);
    const { plan, next_session } = await stored(page);

    await page.getByRole('button', { name: 'Reset all data' }).click();
    await page.getByLabel('Also delete the cloud backup').uncheck();
    await page.getByRole('button', { name: 'Delete everything' }).click();
    await expect(page.getByRole('status').filter({ hasText: 'Everything is deleted.' })).toBeVisible();
    expect((await stored(page)).plan).toBeNull();

    await page.reload();
    await saveCode(page);
    await expect.poll(async () => (await stored(page)).logs.length).toBe(1);
    expect(await stored(page)).toMatchObject({ plan, next_session });
    await settings(page);
    await expect(page.locator('.sync-status')).toHaveText(/^Backed up/);
    expect(await openBox(page, calls.store.box)).toMatchObject({ plan, next_session });
  });

  test("if the cloud copy can't be deleted, nothing is deleted", async ({ page }) => {
    let fail = false;
    await fakeCoach(page, undefined, { sync: () => (fail ? { abort: true } : null) });
    await open(page);
    await makePlan(page);
    await saveCode(page);
    await logWorkout(page);
    await askReset(page);
    fail = true;
    await page.getByRole('button', { name: 'Delete everything' }).click();
    await expect(page.getByRole('status').filter({ hasText: "Couldn't delete the cloud backup, so nothing was deleted." })).toBeVisible();
    expect((await stored(page)).logs).toHaveLength(1);
    expect((await stored(page)).plan).not.toBeNull();
  });
});
