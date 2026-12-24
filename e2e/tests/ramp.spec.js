import AxeBuilder from '@axe-core/playwright';
import { test, expect, open, makePlan, stored, seed, startSession, logSet, DAY } from './helpers.js';

// Ramp sets: warm-up rows before the first barbell lift, climbing to the
// working weight by adding plates, and the plates for the next set.
const card = (page) => page.locator('main section.ex-card.current');
const labels = (page) => card(page).locator('.set:not(.head) .n');
const prev = (page) => card(page).locator('.set:not(.head) .prev');
const weights = (page) => page.getByLabel('Weight in kg');
const reps = (page) => page.getByLabel('Reps', { exact: true });
const plates = (page) => page.locator('main .plates');
const tag = (page) => page.locator('section.wk-tag');
const skipRest = (page) => page.getByRole('button', { name: 'Skip rest' }).click();

/** A clock at `s` seconds, or a second or two later. */
const clock = (s) =>
  new RegExp(`^(${[s, s - 1, s - 2].map((t) => `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`).join('|')})$`);

/** Yesterday's Upper A: the bench at 3 × `kg` × 8 after `warm` warm-ups,
 *  and the lat pulldown at 3 × 60 kg × 8. */
async function lastSession(page, kg, warm = []) {
  const saved = await stored(page);
  const [bench, pulldown] = saved.plan.sessions[0].exercises;
  const sets = (w) => [0, 1, 2].map(() => ({ weight_kg: w, reps: 8, rir: 2, done: true }));
  saved.logs = [{
    started_ms: Date.now() - DAY,
    session_index: 0,
    session_name: 'Upper A',
    exercises: [
      { planned: bench, sets: [...warm.map(([w, r]) => ({ weight_kg: w, reps: r, done: true, kind: 'warmup' })), ...sets(kg)] },
      { planned: pulldown, sets: sets(60) },
    ],
  }];
  await seed(page, saved);
  return saved.plan.sessions[0].exercises[0].rest_s;
}

test.beforeEach(async ({ page }) => {
  await open(page);
  await makePlan(page);
});

test('the first barbell lift starts with ramp sets, and the Tag walks through them', async ({ page }) => {
  // 20 + 20 + 20 a side: 60 kg is 43%, 100 kg 71%.
  const rest = await lastSession(page, 140);
  await startSession(page, 'Upper A');
  await expect(tag(page).locator('h2')).toHaveText('Bench Press');
  await expect(labels(page)).toHaveText(['W', 'W', 'W', '1', '2', '3']);
  for (const [i, kg] of ['20', '60', '100', '140', '140', '140'].entries()) await expect(weights(page).nth(i)).toHaveValue(kg);
  for (const [i, n] of ['8', '5', '3'].entries()) await expect(reps(page).nth(i)).toHaveValue(n);
  await expect(tag(page).locator('.tag-sub')).toHaveText('Warm-up 1 of 3');
  await expect(tag(page).locator('.tag-num')).toHaveText('20 kg × 8');
  await expect(tag(page).locator('.tag-why')).toHaveText('Warming up for 140 kg × 9.');
  await expect(plates(page)).toHaveText(['Empty bar']);

  // A warm-up rests 60 s, then the next one, a plate more.
  await logSet(page, 0, {});
  await expect(tag(page).locator('h2')).toHaveText('Rest');
  await expect(tag(page).locator('.tag-num')).toHaveText(clock(60));
  await expect(tag(page).locator('.tag-sub')).toHaveText('Next: Bench Press, warm-up 2 of 3 · 60 kg × 5');
  await skipRest(page);
  await expect(plates(page)).toHaveText(['Each side: 20']);
  await logSet(page, 1, {});
  await skipRest(page);
  await expect(plates(page)).toHaveText(['Each side: 20 + 20']);
  await logSet(page, 2, {});
  await skipRest(page);
  await expect(tag(page).locator('.tag-sub')).toHaveText('Set 1 of 3');
  await expect(tag(page).locator('.tag-why')).toHaveText('One more rep than last time.');
  await expect(plates(page)).toHaveText(['Each side: 20 + 20 + 20']);

  // The plate line sits under the set it's for.
  const [row, line, after] = await card(page).evaluate((el) =>
    [el.querySelectorAll('.set-wrap')[3], el.querySelector('.plates'), el.querySelectorAll('.set-wrap')[4]].map((e) => e.getBoundingClientRect().toJSON()),
  );
  expect(line.top).toBeGreaterThanOrEqual(row.bottom - 1);
  expect(line.bottom).toBeLessThanOrEqual(after.top + 1);

  // A working set rests the exercise's own time.
  await logSet(page, 3, {});
  await expect(tag(page).locator('.tag-num')).toHaveText(clock(rest));
  const sets = (await stored(page)).active.exercises[0].sets;
  expect(sets.map((s) => [s.weight_kg, s.kind ?? 'normal'])).toEqual([
    [20, 'warmup'], [60, 'warmup'], [100, 'warmup'], [140, 'normal'], [140, 'normal'], [140, 'normal'],
  ]);
});

test('ticking a working set first drops the warm-ups left, which were skipped', async ({ page }) => {
  await lastSession(page, 140);
  await startSession(page, 'Upper A');
  await logSet(page, 3, {});
  await expect(labels(page)).toHaveText(['1', '2', '3']);
  await expect(tag(page).locator('.tag-sub')).toHaveText('Next: Bench Press, set 2 of 3 · 140 kg × 9');
  expect((await stored(page)).active.exercises[0].sets.every((s) => !s.kind)).toBe(true);
});

test('the plates of the ramp stay on for the working sets', async ({ page }) => {
  // 15 + 15 + 10 a side, which ramps better than 25 + 15.
  await lastSession(page, 100);
  await startSession(page, 'Upper A');
  for (const [i, line] of ['Empty bar', 'Each side: 15', 'Each side: 15 + 15', 'Each side: 15 + 15 + 10'].entries()) {
    await expect(plates(page)).toHaveText([line]);
    await logSet(page, i, {});
    await skipRest(page);
  }
  await expect(plates(page)).toHaveText(['Each side: 15 + 15 + 10']);
});

test('with the warm-ups skipped, the plates go on heaviest first', async ({ page }) => {
  await lastSession(page, 100);
  await startSession(page, 'Upper A');
  await logSet(page, 3, {});
  await skipRest(page);
  await expect(labels(page)).toHaveText(['1', '2', '3']);
  await expect(plates(page)).toHaveText(['Each side: 25 + 15']);
});

test('Previous lines up warm-ups with warm-ups and sets with sets', async ({ page }) => {
  await lastSession(page, 140);
  await startSession(page, 'Upper A');
  await expect(prev(page)).toHaveText(['–', '–', '–', '140 × 8', '140 × 8', '140 × 8']);
});

test('Previous shows last time\'s warm-ups against this time\'s', async ({ page }) => {
  await lastSession(page, 140, [[20, 8], [60, 5], [100, 3]]);
  await startSession(page, 'Upper A');
  await expect(prev(page)).toHaveText(['20 × 8', '60 × 5', '100 × 3', '140 × 8', '140 × 8', '140 × 8']);
});

test('no ramp or plates on a cable lift, and none on a first time', async ({ page }) => {
  await lastSession(page, 140);
  await startSession(page, 'Upper A');
  await page.getByRole('button', { name: /^Lat Pulldown: / }).click();
  await expect(page.getByRole('button', { name: 'Options for Lat Pulldown' })).toBeVisible();
  await expect(labels(page)).toHaveText(['1', '2', '3']);
  await expect(plates(page)).toHaveCount(0);
  await page.getByRole('button', { name: 'Discard' }).click();
  await page.getByRole('button', { name: 'Tap again to discard' }).click();

  const saved = await stored(page);
  saved.logs = [];
  await seed(page, saved);
  await startSession(page, 'Upper A');
  await expect(labels(page)).toHaveText(['1', '2', '3']);
  await expect(plates(page)).toHaveCount(0);
});

test('at 320 px the ramp and its plate line fit without sideways scrolling', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await lastSession(page, 180);
  await startSession(page, 'Upper A');
  await logSet(page, 0, {});
  await logSet(page, 1, {});
  await logSet(page, 2, {});
  await skipRest(page);
  await expect(plates(page)).toHaveText(['Each side: 25 + 25 + 25 + 5']);
  const [box, line] = await card(page).evaluate((el) => [el, el.querySelector('.plates')].map((e) => e.getBoundingClientRect().toJSON()));
  expect(line.right).toBeLessThanOrEqual(box.right);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
});

test.describe('accessibility (Chromium)', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'axe scan runs once, in Chromium');
  for (const scheme of ['light', 'dark']) {
    test(`ramp sets and the plate line pass axe in ${scheme} mode`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await lastSession(page, 140);
      await startSession(page, 'Upper A');
      await expect(plates(page)).toHaveText(['Empty bar']);
      const scan = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
      expect(scan.violations.map((v) => v.id)).toEqual([]);
    });
  }
});
