import { test, expect, open, tab, makePlan, stored, seed, startSession, doRampSets, logSet, workout } from './helpers.js';

// What the screens draw: the muscle map, the rest draining the Tag, one pip a
// set, the row to do next, and a trend beside each lift.

const muscle = (scope, name) => scope.locator(`svg.body-map [data-muscle="${name}"]`).first();
const level = async (scope, name) => Number(await muscle(scope, name).getAttribute('data-level'));

test('the next session shows the muscles it trains, main ones brightest', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await tab(page, 'Today');
  const next = page.locator('section.next');
  await expect(next.locator('h2')).toHaveText('Upper A');
  expect(await level(next, 'Chest')).toBeGreaterThan(0);
  expect(await level(next, 'Back')).toBeGreaterThan(0);
  expect(await level(next, 'Quads')).toBe(0);
  // The exercise list says the same in words.
  await expect(next.locator('svg.body-map')).toHaveAttribute('aria-hidden', 'true');
});

test('the volume map follows the logged sets', async ({ page }) => {
  await open(page);
  await makePlan(page);
  const saved = await stored(page);
  const sets = Array.from({ length: 12 }, () => [60, 8, 2]);
  saved.logs = [workout(Date.now() - 3_600_000, [['bench-press', sets]])];
  await seed(page, saved);
  await tab(page, 'Progress');
  const map = page.locator('section.volume');
  expect(await level(map, 'Chest')).toBe(1);
  await expect(muscle(map, 'Chest')).toHaveClass(/met/);
  const triceps = await level(map, 'Triceps');
  expect(triceps).toBeGreaterThan(0);
  expect(triceps).toBeLessThan(1);
  expect(await level(map, 'Calves')).toBe(0);
});

test('one pip a set, and the next set stands out', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  await doRampSets(page);
  const bar = page.getByRole('progressbar', { name: 'Sets done' });
  const total = Number(await bar.getAttribute('aria-valuemax'));
  await expect(bar.locator('i')).toHaveCount(total);
  const before = await bar.locator('i.done').count();
  await expect(page.locator('.set.now')).toHaveCount(1);
  await logSet(page, 0, { kg: 60, reps: 8, rir: 2 });
  await expect(bar.locator('i.done')).toHaveCount(before + 1);
  await expect(page.locator('.set.now')).toHaveCount(1);
  await expect(page.locator('.set.done.now')).toHaveCount(0);
});

test('the Tag drains as the rest runs out', async ({ page }) => {
  await page.clock.install();
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8, rir: 2 });
  const left = () => page.locator('section.wk-tag').evaluate((el) => Number(el.style.getPropertyValue('--left')));
  await expect.poll(left).toBeGreaterThan(0.9);
  await page.clock.runFor(60_000);
  await expect.poll(left).toBeLessThan(0.6);
  await page.getByRole('button', { name: 'Skip rest' }).click();
  await expect.poll(left).toBe(0);
});

test('GO turns the Tag blue at once, with white text on it', async ({ page }) => {
  await page.clock.install();
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  await doRampSets(page);
  await logSet(page, 0, { kg: 60, reps: 8, rir: 2 });
  await page.clock.runFor(121_000);
  const tag = page.locator('section.wk-tag.go');
  await expect(tag).toBeVisible();
  await expect(tag).toHaveCSS('background-color', 'rgb(22, 112, 208)');
  await expect(tag.locator('.tag-sub')).toHaveCSS('color', 'rgb(255, 255, 255)');
  expect(await tag.evaluate((el) => getComputedStyle(el).transitionDuration)).toBe('0s');
});

test('a workout without a hard set shows no map', async ({ page }) => {
  await open(page);
  await makePlan(page);
  // With a weight known, the first lift starts with warm-up sets.
  const saved = await stored(page);
  saved.logs = [workout(Date.now() - 86_400_000, [['bench-press', [[60, 8, 2]]]])];
  await seed(page, saved);
  await startSession(page, 'Upper A');
  await expect(page.locator('section.wk-tag .tag-sub')).toContainText('Warm-up 1');
  await logSet(page, 0, { kg: 20, reps: 8 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await expect(page.locator('section.summary .tag')).toBeVisible();
  await expect(page.locator('section.summary svg.body-map')).toHaveCount(0);
});

test('each lift shows its trend, once there are two workouts', async ({ page }) => {
  await open(page);
  await makePlan(page);
  const saved = await stored(page);
  const day = 86_400_000;
  saved.logs = [
    workout(Date.now() - 9 * day, [['bench-press', [[60, 8, 2]]]]),
    workout(Date.now() - 2 * day, [['bench-press', [[65, 8, 2]]], ['back-squat', [[80, 8, 2]]]]),
  ];
  await seed(page, saved);
  await tab(page, 'Progress');
  await page.getByRole('button', { name: 'Lifts', exact: true }).click();
  await expect(page.locator('button.lift', { hasText: 'Bench Press' }).locator('svg.spark')).toHaveCount(1);
  await expect(page.locator('button.lift', { hasText: 'Back Squat' }).locator('svg.spark')).toHaveCount(0);
});

test('a sheet opens on its title, not with a ring around Close', async ({ page }) => {
  await open(page);
  await page.getByRole('button', { name: 'Settings' }).click();
  const sheet = page.getByRole('dialog', { name: 'Settings' });
  await expect(sheet.getByRole('heading', { name: 'Settings' })).toBeFocused();
});

test('the text faces load from this site, so they work offline', async ({ page }) => {
  await open(page);
  await page.evaluate(() => document.fonts.ready);
  const loaded = await page.evaluate(() =>
    [...document.fonts].filter((f) => f.status === 'loaded').map((f) => `${f.family.replaceAll('"', '')} ${f.weight}`),
  );
  for (const face of ['Barlow 400', 'Barlow 600', 'Barlow Condensed 800']) expect(loaded).toContain(face);
  // The service worker keeps what index.html links, so every face is linked there.
  const linked = await page.locator('link[rel=preload][as=font]').count();
  expect(linked).toBe(await page.evaluate(() => document.fonts.size));
});
