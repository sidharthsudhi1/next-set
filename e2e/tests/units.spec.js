import AxeBuilder from '@axe-core/playwright';
import { test, expect, open, tab, settings, setUnits, makePlan, resume, seed, stored, startSession, logSet, data, workout, DAY } from './helpers.js';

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

/** Another open copy of the app saves the other unit. */
async function switchedElsewhere(page, units) {
  const other = await page.context().newPage();
  await other.goto('/manifest.webmanifest');
  await other.evaluate((u) => {
    const d = JSON.parse(localStorage.getItem('gym-trainer'));
    d.settings.units = u;
    localStorage.setItem('gym-trainer', JSON.stringify(d));
  }, units);
  await other.close();
}

test('a workout on screen follows a switch made in another copy', async ({ page }) => {
  await benched(page, 60);
  await startSession(page, 'Upper A');
  await expect(page.getByLabel('Weight in kg').last()).toBeVisible();
  const before = await weightsStored(page);
  await switchedElsewhere(page, 'Imperial');
  await expect(page.getByLabel('Weight in lb').nth(before[0].indexOf(60))).toHaveValue('132.3');
  await expect(tag(page)).toContainText('lb');
  await noKilograms(main(page));
  expect(await weightsStored(page)).toEqual(before);
});

test('the finish summary follows a switch', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await expect(page.locator('section.summary .tag-num')).toHaveText('480 kg');
  await settings(page);
  await setUnits(page, 'lb, in');
  await expect(page.locator('section.summary .tag-num')).toHaveText('1,058 lb');
});

test('Body follows a switch and keeps what is typed', async ({ page }) => {
  await open(page);
  await seed(page, data({ body: [{ id: 'a', at_ms: Date.now() - DAY, measure: 'bodyweight', value: 80 }] }));
  await tab(page, 'Progress');
  await page.getByRole('group', { name: 'Progress views' }).getByRole('button', { name: 'Body' }).click();
  await page.getByLabel('Value in kg').fill('180');
  await settings(page);
  await setUnits(page, 'lb, in');
  await page.getByRole('dialog', { name: 'Settings' }).getByRole('button', { name: 'Close' }).click();
  await expect(page.getByLabel('Value in lb')).toHaveValue('180');
  await expect(page.locator('.tag .body-now')).toHaveText('176.4 lb');
  await page.getByRole('button', { name: 'Add', exact: true }).click();
  await expect(page.locator('.tag .body-now')).toHaveText('180 lb');
  expect((await stored(page)).body[1].value).toBeCloseTo(180 * LB, 3);
});

/** Progress on `part`, with these workouts and measurements, in pounds. */
async function progress(page, part, extra) {
  await open(page);
  const d = data(extra);
  d.settings.units = 'Imperial';
  await seed(page, d);
  await tab(page, 'Progress');
  await page.getByRole('group', { name: 'Progress views' }).getByRole('button', { name: part }).click();
}

test('lifts and records in pounds', async ({ page }) => {
  const logs = [
    workout(Date.now() - 2 * DAY, [['bench-press', [[95, 5, 2]]]]),
    workout(Date.now() - DAY, [['bench-press', [[100, 5, 2]]]]),
  ];
  await progress(page, 'Overview', { logs });
  await expect(page.locator('section.stats')).toContainText('Lb, last 7 days');
  // 975 kg over the two days.
  await expect(page.locator('ul.workouts li').first()).toContainText('1,102 lb');
  await noKilograms(main(page));

  await page.getByRole('group', { name: 'Progress views' }).getByRole('button', { name: 'Lifts' }).click();
  await expect(page.locator('button.lift')).toContainText('est. max 272 lb');
  await page.locator('button.lift').click();
  await expect(page.locator('.lift-page .tag-num')).toHaveText('272 lb');
  await expect(page.locator('ul.records li').first()).toContainText('220.5 lb');
  await expect(page.locator('ul.hist li').first()).toContainText('220.5 lb × 5 @ RIR 2');
  await expect(page.getByRole('img', { name: 'Estimated max went from 258 to 272 lb over 2 workouts.' })).toBeVisible();
  await expect(page.locator('main .hi')).toHaveText('272');
  await noKilograms(main(page));
});

test('editing an old workout leaves untouched weights alone', async ({ page }) => {
  await progress(page, 'Overview', { logs: [workout(Date.now() - DAY, [['bench-press', [[60, 8, 2], [60, 8, 2]]]])] });
  const edit = async () => page.getByRole('button', { name: /^Edit Upper A/ }).click();
  const save = page.getByRole('button', { name: 'Save changes' });
  const sets = async () => (await stored(page)).logs[0].exercises[0].sets;

  await edit();
  await expect(page.getByLabel('Weight in lb').first()).toHaveValue('132.3');
  await page.getByLabel('Reps', { exact: true }).first().fill('9');
  await save.click();
  await expect(save).toBeHidden();
  expect((await sets()).map((s) => [s.weight_kg, s.reps])).toEqual([[60, 9], [60, 8]]);

  await edit();
  await page.getByLabel('Weight in lb').first().fill('140,5');
  await save.click();
  await expect(save).toBeHidden();
  const after = await sets();
  expect(after[0].weight_kg).toBeCloseTo(63.73, 3);
  expect(after[1].weight_kg).toBe(60);
});

test('measurements in pounds and inches', async ({ page }) => {
  await progress(page, 'Body');
  const error = page.locator('form.body-form .form-error');
  const add = page.getByRole('button', { name: 'Add', exact: true });
  const weight = page.getByLabel('Value in lb');
  await weight.fill('8');
  await add.click();
  await expect(error).toHaveText('Enter your bodyweight in lb, like 177.5.');
  await weight.fill('141');
  await add.click();
  await expect(error).toHaveText('');
  await expect(page.locator('.tag .body-now')).toHaveText('141 lb');
  await weight.fill('139,5');
  await add.click();
  await expect(page.locator('.tag .tag-sub')).toContainText('−1.5 lb since');
  await expect(page.getByRole('img', { name: 'Bodyweight went from 141 to 139.5 lb over 2 entries.' })).toBeVisible();
  const entries = (await stored(page)).body;
  expect(entries[0].value).toBeCloseTo(141 * LB, 3);

  await page.getByLabel('Measure').selectOption('Waist');
  await page.getByLabel('Value in inches').fill('2');
  await add.click();
  await expect(error).toHaveText('Enter your waist in inches, like 33.');
  await page.getByLabel('Value in inches').fill('33.5');
  await add.click();
  await expect(page.locator('section.card.measure .body-now')).toHaveText('33.5 in');
  await noKilograms(main(page));
});

const setup = (page) => page.locator('section.setup');
const plan = (page) => setup(page).getByRole('button', { name: 'Make my plan' });
const setupError = (page) => setup(page).locator('.form-error');
const YEAR = new Date().getFullYear() - 30;

test('first setup in pounds', async ({ page }) => {
  await open(page);
  await expect(setup(page).locator('button, input, select').first()).toHaveText('kg, cm');
  await expect(setup(page)).toContainText('Your starting weights (optional)');
  await expect(setup(page)).toContainText('These give a first weight to try on each lift.');

  // A number already typed stays, in the new unit.
  await setup(page).getByLabel('Bodyweight in kg').fill('180');
  await setup(page).getByRole('button', { name: 'lb, in' }).click();
  await expect(setup(page).getByLabel('Bodyweight in lb')).toHaveValue('180');
  await setup(page).getByLabel('Sex').selectOption('Male');
  await setup(page).getByLabel('Year of birth').fill(String(YEAR));
  await plan(page).click();
  await expect(page.getByRole('heading', { name: 'Weekly volume' })).toBeVisible();

  const saved = await stored(page);
  expect([saved.settings.units, saved.settings.sex, saved.settings.born]).toEqual(['Imperial', 'Male', YEAR]);
  expect(saved.body.map((e) => e.measure)).toEqual(['bodyweight']);
  expect(saved.body[0].value).toBeCloseTo(81.647, 3);
  await tab(page, 'Today');
  await expect(page.locator('section.next')).toContainText('Bench Press');
  await expect(page.locator('section.next')).toContainText('85 lb');
});

test('starting weights are optional', async ({ page }) => {
  await open(page);
  await makePlan(page);
  const { settings: s, body = [] } = await stored(page);
  expect([s.units, s.sex, s.born, body]).toEqual([undefined, undefined, undefined, []]);
});

test("a value that can't be right stops the plan", async ({ page }) => {
  await open(page);
  await setup(page).getByRole('button', { name: 'lb, in' }).click();
  const born = setup(page).getByLabel('Year of birth');
  const weight = setup(page).getByLabel('Bodyweight in lb');
  await born.fill('19');
  await plan(page).click();
  await expect(setupError(page)).toHaveText('Enter the year you were born, like 1990.');
  await born.fill('');
  await weight.fill('8');
  await plan(page).click();
  await expect(setupError(page)).toHaveText('Enter your bodyweight in lb, like 177.5.');
  expect((await stored(page)).plan).toBeNull();

  await weight.fill('');
  await plan(page).click();
  await expect(page.getByRole('heading', { name: 'Weekly volume' })).toBeVisible();
  expect((await stored(page)).body ?? []).toEqual([]);
});

test('a decimal comma works in the setup bodyweight', async ({ page }) => {
  await open(page);
  await setup(page).getByRole('button', { name: 'lb, in' }).click();
  await setup(page).getByLabel('Bodyweight in lb').fill('140,5');
  await plan(page).click();
  await expect(page.getByRole('heading', { name: 'Weekly volume' })).toBeVisible();
  expect((await stored(page)).body[0].value).toBeCloseTo(140.5 * LB, 3);
});

test('a weigh-in from before the plan is not asked for again', async ({ page }) => {
  await open(page);
  await seed(page, data({ body: [{ id: 'a', at_ms: Date.now() - DAY, measure: 'bodyweight', value: 80 }] }));
  await tab(page, 'Program');
  await expect(setup(page).getByLabel('Year of birth')).toBeVisible();
  await expect(setup(page).getByLabel(/^Bodyweight/)).toHaveCount(0);
  await plan(page).click();
  await expect(page.getByRole('heading', { name: 'Weekly volume' })).toBeVisible();
  expect((await stored(page)).body).toHaveLength(1);
});

test('a new plan keeps units, sex and birth year', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await tab(page, 'Progress');
  await page.getByRole('group', { name: 'Progress views' }).getByRole('button', { name: 'Body' }).click();
  await page.getByLabel('Sex').selectOption('Female');
  await page.getByLabel('Year of birth').fill('1990');
  await page.getByLabel('Year of birth').blur();

  await tab(page, 'Program');
  await setup(page).getByRole('button', { name: 'Edit' }).click();
  await expect(setup(page).getByRole('group', { name: 'Units' })).toHaveCount(0);
  await expect(setup(page).getByLabel('Year of birth')).toHaveCount(0);
  // The form is open while the units change in Settings.
  await settings(page);
  await setUnits(page, 'lb, in');
  await makePlan(page, { days: 3 });
  const s = (await stored(page)).settings;
  expect([s.days, s.units, s.sex, s.born]).toEqual([3, 'Imperial', 'Female', 1990]);
});

test('the setup form fits 320 px and passes axe', async ({ page, browserName }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 320, height: 800 });
  await open(page);
  await setup(page).getByLabel('Year of birth').fill('19');
  await plan(page).click();
  await expect(setupError(page)).not.toBeEmpty();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  if (browserName !== 'chromium') return;
  for (const colorScheme of ['light', 'dark']) {
    await page.emulateMedia({ colorScheme });
    const { violations } = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
    expect(violations.map((v) => `${colorScheme}: ${v.id} on ${v.nodes.map((n) => n.target.join(' '))}`)).toEqual([]);
  }
});
