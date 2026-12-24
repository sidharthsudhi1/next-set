import AxeBuilder from '@axe-core/playwright';
import { test, expect, open, makePlan, stored, seed, startSession, logSet, doRampSets, DAY } from './helpers.js';

// The Tag's reason row: why this target, or what set 1 showed. The bench
// starts with one ramp set, the empty bar, so set 1 is the second row.
const why = (page) => page.locator('section.wk-tag .tag-why');
const weights = (page) => page.getByLabel('Weight in kg');

/** Upper A's first lift, 3 × 80 kg × 8 at 2 in reserve, `daysAgo` days ago. */
async function lastBench(page, daysAgo, kg = 80) {
  const saved = await stored(page);
  const bench = saved.plan.sessions[0].exercises[0];
  saved.logs = [{
    started_ms: Date.now() - daysAgo * DAY,
    session_index: 0,
    session_name: 'Upper A',
    exercises: [{ planned: bench, sets: [0, 1, 2].map(() => ({ weight_kg: kg, reps: 8, rir: 2, done: true })) }],
  }];
  await seed(page, saved);
}

test.beforeEach(async ({ page }) => {
  await open(page);
  await makePlan(page);
});

test.describe('back after a break', () => {
  // 10 weeks away: 80 kg becomes 70 kg × 8, 13% lighter.
  test.beforeEach(async ({ page }) => {
    await lastBench(page, 70);
    await startSession(page, 'Upper A');
    await doRampSets(page);
    await expect(page.locator('section.wk-tag .tag-num')).toHaveText('70 kg × 8');
  });

  test('set 1 is open, and the reason shows once it is done', async ({ page }) => {
    await expect(why(page)).toHaveText('Set 1: as many reps as you can, stopping with about 2 left.');
    await logSet(page, 3, { reps: 8 });
    await page.getByRole('button', { name: 'Skip rest' }).click();
    await expect(why(page)).toHaveText('First time in 10 weeks: 13% lighter to ease back in.');
    await expect(page.getByRole('button', { name: /^Use / })).toHaveCount(0);
  });

  test('set 1 three reps short offers a lighter weight for the rest, used only on a tap', async ({ page }) => {
    await logSet(page, 3, { reps: 5 });
    // During the rest, while the plates can change.
    await expect(why(page)).toHaveText('Set 1: 3 reps short of the target.');
    await expect(page.locator('section.wk-tag [aria-live]')).toHaveText('Set 1: 3 reps short of the target. Use 67.5 kg for the rest?');
    const use = page.getByRole('button', { name: 'Use 67.5 kg' });
    await expect(use).toBeVisible();
    await expect(weights(page).nth(4)).toHaveValue('70');
    await expect(weights(page).nth(5)).toHaveValue('70');

    await use.click();
    await expect(weights(page).nth(4)).toHaveValue('67.5');
    await expect(weights(page).nth(5)).toHaveValue('67.5');
    await expect(use).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Skip rest' })).toBeVisible();
    await expect(page.locator('section.wk-tag .tag-sub')).toHaveText('Next: Bench Press, set 2 of 3 · 67.5 kg × 8');
    const sets = (await stored(page)).active.exercises[0].sets;
    expect(sets.map((s) => [s.weight_kg, s.reps, !!s.done, s.kind ?? 'normal'])).toEqual([
      [20, 8, true, 'warmup'], [40, 5, true, 'warmup'], [60, 2, true, 'warmup'],
      [70, 5, true, 'normal'], [67.5, 8, false, 'normal'], [67.5, 8, false, 'normal'],
    ]);
  });

  test('set 1 four reps past the target offers a heavier weight', async ({ page }) => {
    await logSet(page, 3, { reps: 12 });
    await expect(why(page)).toHaveText('Set 1: 4 reps past the target.');
    await page.getByRole('button', { name: 'Use 72.5 kg' }).click();
    await expect(weights(page).nth(4)).toHaveValue('72.5');
  });

  test('set 1 close to the target offers nothing', async ({ page }) => {
    await logSet(page, 3, { reps: 6 });
    await expect(page.getByRole('button', { name: 'Skip rest' })).toBeVisible();
    await expect(page.getByRole('button', { name: /^Use / })).toHaveCount(0);
  });

  test('at 320 px the offer fits its row without sideways scrolling', async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 640 });
    const row = page.locator('section.wk-tag .tag-row');
    await logSet(page, 3, { reps: 5 });
    const use = page.getByRole('button', { name: 'Use 67.5 kg' });
    await expect(use).toBeVisible();
    // The row keeps its height, the button stays inside it, the reason
    // isn't cut off, and nothing is wider than the screen.
    const box = await row.boundingBox();
    expect(box.height).toBe(44);
    const button = await use.boundingBox();
    expect(button.x + button.width).toBeLessThanOrEqual(box.x + box.width);
    expect(await why(page).evaluate((el) => el.scrollHeight <= el.clientHeight)).toBe(true);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  });
});

test('on a usual day set 1 is not open, and a short set 1 offers nothing', async ({ page }) => {
  await lastBench(page, 1, 60);
  await startSession(page, 'Upper A');
  await doRampSets(page);
  await expect(why(page)).toHaveText('One more rep than last time.');
  await logSet(page, 2, { reps: 5 });
  await page.getByRole('button', { name: 'Skip rest' }).click();
  await expect(why(page)).toHaveText('One more rep than last time.');
  await expect(page.getByRole('button', { name: /^Use / })).toHaveCount(0);
});

test.describe('accessibility (Chromium)', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'axe scan runs once, in Chromium');
  for (const scheme of ['light', 'dark']) {
    test(`the offer after set 1 passes axe in ${scheme} mode`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await lastBench(page, 70);
      await startSession(page, 'Upper A');
      await doRampSets(page);
      await logSet(page, 3, { reps: 5 });
      await expect(page.getByRole('button', { name: 'Use 67.5 kg' })).toBeVisible();
      const scan = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
      expect(scan.violations.map((v) => v.id)).toEqual([]);
    });
  }
});
