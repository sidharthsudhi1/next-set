import { test, expect, open, tab, settings, setUnits, makePlan, resume, seed, stored, startSession, logSet, DAY } from './helpers.js';

const LB = 0.45359237;
const main = (page) => page.locator('main');
const tag = (page) => page.locator('section.wk-tag');
const skipRest = (page) => page.getByRole('button', { name: 'Skip rest' }).click();
const weightsStored = async (page) => (await stored(page)).active.exercises.map((e) => e.sets.map((s) => s.weight_kg));

/** As the screen reads it: plain text content runs "kg" into the next word. */
const noKilograms = (part) => expect(part).not.toContainText(/\bkg\b/i, { useInnerText: true });

/** A plan, and yesterday's bench of three sets of `kg` × 8. */
async function benched(page, kg, units) {
  await open(page);
  await makePlan(page);
  const saved = await stored(page);
  if (units) saved.settings.units = units;
  saved.logs = [{
    started_ms: Date.now() - DAY,
    session_index: 0,
    session_name: 'Upper A',
    exercises: [{
      planned: saved.plan.sessions[0].exercises[0],
      sets: [0, 1, 2].map(() => ({ weight_kg: kg, reps: 8, rir: 2, done: true })),
    }],
  }];
  await seed(page, saved);
}

test('units: chosen in Settings and kept', async ({ page }) => {
  await open(page);
  await settings(page);
  const units = page.getByRole('dialog', { name: 'Settings' }).getByRole('group', { name: 'Units' });
  const kg = units.getByRole('button', { name: 'kg, cm' });
  const lb = units.getByRole('button', { name: 'lb, in' });
  await expect(kg).toHaveAttribute('aria-pressed', 'true');
  await expect(lb).toHaveAttribute('aria-pressed', 'false');

  await setUnits(page, 'lb, in');
  await expect(kg).toHaveAttribute('aria-pressed', 'false');
  await expect.poll(async () => (await stored(page)).settings.units).toBe('Imperial');

  await page.reload();
  await settings(page);
  await expect(lb).toHaveAttribute('aria-pressed', 'true');

  await setUnits(page, 'kg, cm');
  await expect.poll(async () => 'units' in (await stored(page)).settings).toBe(false);
});

test('a workout in pounds', async ({ page }) => {
  await benched(page, Math.fround(135 * LB), 'Imperial');
  await tab(page, 'Today');
  await expect(main(page)).toContainText('135 lb');
  await noKilograms(main(page));

  await main(page).getByRole('button', { name: /^Bench Press/ }).click();
  const how = page.getByRole('dialog', { name: 'Bench Press' });
  await expect(how).toContainText('Next: 135 lb × 9.');
  await expect(how).toContainText('180 lb');
  await noKilograms(how);
  await how.getByRole('button', { name: 'Close' }).click();

  await startSession(page, 'Upper A');
  const weights = page.getByLabel('Weight in lb');
  const plates = page.locator('main .plates');
  for (const [i, lb] of ['45', '95', '115', '135', '135', '135'].entries()) await expect(weights.nth(i)).toHaveValue(lb);
  await expect(page.locator('section.ex-card.current .prev').nth(3)).toHaveText('135 × 8');
  for (const [i, line] of ['Empty bar', 'Each side: 25', 'Each side: 25 + 10'].entries()) {
    await expect(plates).toHaveText([line]);
    await logSet(page, i, {});
    await skipRest(page);
  }
  await expect(plates).toHaveText(['Each side: 25 + 10 + 10']);
  await expect(tag(page).locator('.tag-num')).toHaveText('135 lb × 9');
  await noKilograms(main(page));

  // A decimal comma, stored in kilograms.
  await logSet(page, 3, { kg: '137,5', reps: 9, unit: 'lb' });
  await skipRest(page);
  expect((await weightsStored(page))[0][3]).toBeCloseTo(62.369, 3);
  await expect(weights.nth(3)).toHaveValue('137,5');

  await page.getByRole('button', { name: 'Finish workout' }).click();
  // 137.5 × 9. No record: the 135 × 8 had 2 reps left.
  await expect(page.locator('section.summary .tag-num')).toHaveText('1,238 lb');
  await noKilograms(page.locator('section.summary'));
});

test('switching with a workout minimised', async ({ page }) => {
  await benched(page, 60);
  await startSession(page, 'Upper A');
  await expect(page.getByLabel('Weight in kg').last()).toBeVisible();
  const before = await weightsStored(page);
  expect(before[0]).toContain(60);
  const first = before[0].indexOf(60);

  await page.getByRole('button', { name: 'Minimise workout' }).click();
  await settings(page);
  await setUnits(page, 'lb, in');
  await page.getByRole('dialog', { name: 'Settings' }).getByRole('button', { name: 'Close' }).click();
  await resume(page);
  await expect(page.getByLabel('Weight in lb').nth(first)).toHaveValue('132.3');
  await noKilograms(main(page));
  expect(await weightsStored(page)).toEqual(before);
});
