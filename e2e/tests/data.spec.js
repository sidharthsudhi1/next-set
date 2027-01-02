import fs from 'node:fs';
import { test, expect, open, tab, settings, makePlan, stored, seed, startSession, logSet, data, workout, DAY } from './helpers.js';

const file = (name, body, mimeType = 'application/json') => ({ name, mimeType, buffer: Buffer.from(body) });
const importFile = (page, f) => page.locator('input[type=file]').setInputFiles(f);

test('export downloads exactly what is stored', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8, rir: 2 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  const before = await stored(page);
  await settings(page);
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    page.getByRole('button', { name: 'Export backup' }).click(),
  ]);
  expect(download.suggestedFilename()).toMatch(/^zero-one-backup-\d{4}-\d{2}-\d{2}\.json$/);
  const exported = JSON.parse(fs.readFileSync(await download.path(), 'utf8'));
  expect(exported).toEqual(before);
  await expect(page.getByText('Backup saved.')).toBeVisible();
  await expect(page.getByText(/^Last backup: \d{1,2} [A-Z][a-z]{2} \d{4}$/)).toBeVisible();
  expect((await stored(page)).last_backup_ms).toBeGreaterThan(0);
});

test('import asks first, and Cancel changes nothing', async ({ page }) => {
  await open(page);
  await makePlan(page);
  const before = await stored(page);
  await settings(page);
  const backup = data({ logs: [workout(1, [['bench-press', [[50, 8, 2]]]]), workout(2, [['back-squat', [[90, 5, 2]]]])] });
  await importFile(page, file('backup.json', JSON.stringify(backup)));
  await expect(page.getByText('Replace everything on this phone with this backup (2 workouts)?')).toBeVisible();
  await page.getByRole('button', { name: 'Cancel' }).click();
  await expect(page.locator('.warn')).toHaveCount(0);
  expect(await stored(page)).toEqual(before);
});

test('import replaces everything and the same file can be picked twice', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await settings(page);
  const backup = data({ logs: [workout(Date.now() - DAY, [['bench-press', [[50, 8, 2]]]])] });
  for (let round = 0; round < 2; round++) {
    await importFile(page, file('backup.json', JSON.stringify(backup)));
    await page.getByRole('button', { name: 'Replace' }).click();
    await expect(page.getByText('Backup restored.')).toBeVisible();
  }
  // The import replaced the plan, so it is stamped as this phone's latest change.
  const saved = await stored(page);
  expect(saved).toEqual({ ...backup, updated_ms: expect.any(Number) });
  expect(saved.updated_ms).toBeGreaterThan(0);
  await tab(page, 'Progress');
  await page.getByRole('button', { name: 'Lifts', exact: true }).click();
  await expect(page.locator('button.lift', { hasText: 'Bench Press' })).toBeVisible();
});

test('rejects files that are not backups', async ({ page }) => {
  await open(page);
  await makePlan(page);
  const before = await stored(page);
  await settings(page);
  const bad = [
    file('broken.json', '{"version": 1, "logs": ['),
    file('other.json', '{"hello": "world"}'),
    file('future.json', '{"version": 2}'),
    file('photo.png', '\x89PNG\r\n\x1a\n', 'image/png'),
  ];
  const msg = page.locator('section.card', { has: page.getByRole('heading', { name: 'Backup file' }) }).locator('p.msg');
  for (const f of bad) {
    await importFile(page, f);
    await expect(msg, f.name).not.toBeEmpty();
    await expect(page.locator('.warn')).toHaveCount(0);
  }
  await expect(msg).toContainText('Not a Zero-One backup');
  expect(await stored(page)).toEqual(before);
});

test('a backup with a workout in progress resumes it', async ({ page }) => {
  await open(page);
  await settings(page);
  const active = workout(Date.now(), [['back-squat', [[100, 5, 2]]]], 'Lower A');
  active.exercises[0].sets.push({ weight_kg: 100, reps: 0, rir: null, done: false });
  await importFile(page, file('b.json', JSON.stringify(data({ active }))));
  await page.getByRole('button', { name: 'Replace' }).click();
  // Restored in the background: the bar and the Today tab lead back to it.
  await expect(page.locator('.wk-mini')).toContainText('Lower A');
  await tab(page, 'Today');
  await page.getByRole('button', { name: 'Resume workout' }).click();
  await expect(page.locator('h2.page')).toHaveText('Lower A');
  await expect(page.locator('.set.done')).toHaveCount(1);
  await expect(page.getByLabel('Weight in kg').nth(1)).toHaveValue('100');
});

test.describe('damaged storage', () => {
  test.use({ allowedErrors: [/saved data unreadable/] });
  test('unreadable saved data is kept aside, not overwritten', async ({ page }) => {
    await open(page);
    await page.evaluate(() => localStorage.setItem('gym-trainer', '{broken'));
    await page.reload();
    await expect(page.getByRole('heading', { name: 'Your setup' })).toBeVisible();
    expect(await page.evaluate(() => localStorage.getItem('gym-trainer-unreadable'))).toBe('{broken');
    expect((await stored(page)).version).toBe(1);
  });
});

test.describe('full storage', () => {
  test.use({ allowedErrors: [/could not save/] });
  test('the app keeps working when saving fails', async ({ page }) => {
    await open(page);
    await page.evaluate(() => {
      Storage.prototype.setItem = () => {
        throw new DOMException('full', 'QuotaExceededError');
      };
    });
    await makePlan(page);
    await startSession(page, 'Upper A');
    await logSet(page, 0, { kg: 60, reps: 8 });
    await expect(page.locator('.set.done')).toHaveCount(1);
  });
});

test('seeded data survives a reload untouched', async ({ page }) => {
  await open(page);
  const backup = data({ logs: [workout(5, [['deadlift', [[140, 3, 2]]]])], next_session: 0 });
  await seed(page, backup);
  await page.reload();
  expect(await stored(page)).toEqual(backup);
});
