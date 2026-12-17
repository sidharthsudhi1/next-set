import { test, expect, open, tab, seed, data, workout, stored, DAY } from './helpers.js';

const now = (page) => page.evaluate(() => Date.now());
const sets = (n, kg = 60) => Array.from({ length: n }, () => [kg, 8, 2]);
const part = (page, name) => page.getByRole('button', { name, exact: true }).click();
const row = (page, muscle) => page.locator('ul.bars li', { hasText: muscle });

test.describe('in UTC on 3 Dec 2026', () => {
  test.use({ timezoneId: 'UTC' });

  test('the calendar marks training days and pages back through months', async ({ page }) => {
    await page.clock.install({ time: Date.UTC(2026, 11, 3, 12) });
    await open(page);
    const day = (d, m = 11, h = 9) => Date.UTC(2026, m, d, h);
    await seed(page, data({
      logs: [
        workout(day(20, 10), [['bench-press', sets(3)]]),
        workout(day(1), [['bench-press', sets(3)]]),
        workout(day(2), [['bench-press', sets(3)]]),
        workout(day(2, 11, 18), [['lat-pulldown', sets(3)]]),
      ],
    }));
    await tab(page, 'Progress');
    const cal = page.locator('section.calendar');
    await expect(cal.locator('h2')).toHaveText('December 2026');
    await expect(cal.locator('td.on')).toHaveText([/^1\b/, /^2\b/]);
    // 1 Dec 2026 is a Tuesday: Monday's cell is blank.
    await expect(cal.locator('tbody tr').first().locator('td').nth(0)).toHaveText('');
    await expect(cal.locator('.legend')).toHaveText('Trained on 2 days this month.');
    // Nothing to see after this month.
    await expect(cal.getByRole('button', { name: 'Next month' })).toHaveCount(0);
    await cal.getByRole('button', { name: 'Previous month' }).click();
    await expect(cal.locator('h2')).toHaveText('November 2026');
    await expect(cal.locator('td.on')).toHaveText([/^20\b/]);
    await cal.getByRole('button', { name: 'Next month' }).click();
    await expect(cal.locator('h2')).toHaveText('December 2026');
  });

  test('muscle volume averages over 7 days, 4 weeks or 12 weeks', async ({ page }) => {
    await page.clock.install({ time: Date.UTC(2026, 11, 3, 12) });
    await open(page);
    const t = await now(page);
    await seed(page, data({
      logs: [workout(t - 10 * DAY, [['bench-press', sets(6)]]), workout(t - DAY, [['bench-press', sets(6)]])],
    }));
    await tab(page, 'Progress');
    await expect(row(page, 'Chest').locator('.num')).toHaveText('6 / 10');
    await part(page, '4 weeks');
    await expect(page.getByRole('button', { name: '4 weeks' })).toHaveAttribute('aria-pressed', 'true');
    await expect(row(page, 'Chest').locator('.num')).toHaveText('3 / 10');
    await part(page, '12 weeks');
    await expect(row(page, 'Chest').locator('.num')).toHaveText('1 / 10');
  });
});

test('a finished workout can be corrected, and deleted', async ({ page }) => {
  await open(page);
  const t = await now(page);
  const started = t - DAY;
  await seed(page, data({ logs: [workout(started, [['bench-press', sets(3)]])] }));
  await tab(page, 'Progress');
  await expect(page.locator('ul.workouts li')).toContainText('3 sets · 1,440 kg');
  await page.getByRole('button', { name: /^Edit Upper A, / }).click();
  const sheet = page.getByRole('dialog', { name: 'Edit workout' });
  await sheet.getByLabel('Weight in kg').first().fill('62.5');
  await sheet.getByRole('button', { name: 'Remove Bench Press set 3' }).click();
  await expect(sheet.getByLabel('Reps')).toHaveCount(2);
  // Typing keeps its place: the first field still holds the new weight.
  await expect(sheet.getByLabel('Weight in kg').first()).toHaveValue('62.5');
  await sheet.getByRole('button', { name: 'Save changes' }).click();
  await expect(sheet).toBeHidden();
  let w = (await stored(page)).logs[0];
  expect(w.exercises[0].sets.map((s) => s.weight_kg)).toEqual([62.5, 60]);
  expect(w.edited_ms).toBeGreaterThan(0);
  await expect(page.locator('ul.workouts li')).toContainText('2 sets');

  // A set left at 0 reps is dropped.
  await page.getByRole('button', { name: /^Edit Upper A, / }).click();
  await sheet.getByLabel('Reps').nth(1).fill('0');
  await sheet.getByRole('button', { name: 'Save changes' }).click();
  w = (await stored(page)).logs[0];
  expect(w.exercises[0].sets).toHaveLength(1);

  await page.getByRole('button', { name: /^Edit Upper A, / }).click();
  await sheet.getByRole('button', { name: 'Delete workout' }).click();
  expect((await stored(page)).logs).toHaveLength(1);
  await sheet.getByRole('button', { name: 'Tap again to delete' }).click();
  const saved = await stored(page);
  expect(saved.logs).toEqual([]);
  expect(saved.deleted_logs).toEqual([started]);
  await expect(page.getByText('Finish a workout to see history here.')).toBeVisible();
});

test('the workout list shows the latest ten, then all on request', async ({ page }) => {
  await open(page);
  const t = await now(page);
  const logs = Array.from({ length: 12 }, (_, i) => workout(t - (12 - i) * DAY, [['bench-press', sets(1)]], `Session ${i + 1}`));
  await seed(page, data({ logs }));
  await tab(page, 'Progress');
  const rows = page.locator('ul.workouts li');
  await expect(rows).toHaveCount(10);
  await expect(rows.first()).toContainText('Session 12');
  await page.getByRole('button', { name: 'Show all 12' }).click();
  await expect(rows).toHaveCount(12);
});

test('a lift page shows the best weight for 1, 3, 5 and 10 reps', async ({ page }) => {
  await open(page);
  const t = await now(page);
  await seed(page, data({
    logs: [
      workout(t - 3 * DAY, [['bench-press', [[100, 5, 1], [80, 10, 1]]]]),
      workout(t - DAY, [['bench-press', [[110, 3, 0], [100, 6, 1]]]]),
    ],
  }));
  await tab(page, 'Progress');
  await part(page, 'Lifts');
  await page.locator('button.lift', { hasText: 'Bench Press' }).click();
  const records = page.locator('ul.records li');
  await expect(records).toHaveCount(4);
  await expect(records.nth(0)).toContainText('1 rep110 kg');
  await expect(records.nth(1)).toContainText('3 reps110 kg');
  await expect(records.nth(2)).toContainText('5 reps100 kg');
  await expect(records.nth(3)).toContainText('10 reps80 kg');
  await page.getByRole('button', { name: 'All lifts' }).click();
  await expect(page.locator('button.lift')).toHaveCount(1);
});

test('bodyweight and measurements: add, check, chart and delete', async ({ page }) => {
  await open(page);
  await tab(page, 'Progress');
  await part(page, 'Body');
  await expect(page.getByText('Weigh in now and then, and the trend shows up here.')).toBeVisible();
  const value = page.getByLabel('Value in kg');
  const add = page.getByRole('button', { name: 'Add', exact: true });
  await value.fill('8');
  await add.click();
  await expect(page.getByRole('alert')).toHaveText('Enter your bodyweight in kg, like 80.5.');
  await value.fill('80.5');
  await add.click();
  await expect(page.locator('form .form-error')).toBeEmpty();
  await expect(value).toHaveValue('');
  await value.fill('80,0');
  await add.click();

  const weight = page.locator('section.measure', { has: page.locator('h2', { hasText: 'Bodyweight' }) });
  await expect(weight.locator('.body-now .v')).toHaveText('80');
  await expect(weight).toContainText('−0.5 kg since');
  await expect(weight.locator('svg.trend')).toHaveAttribute('aria-label', 'Bodyweight went from 80.5 to 80 kg over 2 entries.');

  await page.getByLabel('Measure').selectOption('Waist');
  await page.getByLabel('Value in cm').fill('84');
  await add.click();
  await expect(page.locator('section.card h2', { hasText: 'Waist' })).toBeVisible();

  const del = weight.getByRole('button', { name: /^Delete 80 kg,/ });
  await del.click();
  await expect(weight.getByRole('button', { name: /^Tap again to delete 80 kg,/ })).toBeVisible();
  await weight.getByRole('button', { name: /^Tap again to delete 80 kg,/ }).click();
  await expect(weight.locator('.body-now .v')).toHaveText('80.5');
  await expect(weight.locator('svg.trend')).toHaveCount(0);
  const body = (await stored(page)).body;
  expect(body.map((e) => [e.measure, e.value, e.deleted ?? false])).toEqual([
    ['bodyweight', 80.5, false],
    ['bodyweight', 80, true],
    ['waist', 84, false],
  ]);
});

test('about you: sex and year of birth are kept for first guesses at weights', async ({ page }) => {
  await open(page);
  await tab(page, 'Progress');
  await part(page, 'Body');
  const about = page.locator('section.about-you');
  await expect(about.locator('h2')).toHaveText('About you');
  const sex = about.getByLabel('Sex');
  await expect(sex.locator('option')).toHaveText(['Not set', 'Male', 'Female']);
  await sex.selectOption('Female');
  const born = about.getByLabel('Year of birth');
  await born.fill('19');
  await born.blur();
  await expect(about.locator('.form-error')).toHaveText('Enter the year you were born, like 1990.');
  await born.fill('1990');
  await born.blur();
  await expect(about.locator('.form-error')).toBeEmpty();
  let saved = (await stored(page)).settings;
  expect([saved.sex, saved.born]).toEqual(['Female', 1990]);

  await page.reload();
  await tab(page, 'Progress');
  await part(page, 'Body');
  await expect(sex).toHaveValue('Female');
  await expect(born).toHaveValue('1990');
  await sex.selectOption('Not set');
  await born.fill('');
  await born.blur();
  saved = (await stored(page)).settings;
  expect([saved.sex, saved.born]).toEqual([undefined, undefined]);
});
