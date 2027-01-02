import AxeBuilder from '@axe-core/playwright';
import { test, expect, open, tab, settings, setUnits, makePlan, seed, stored, data, DAY } from './helpers.js';

const setup = (page) => page.locator('section.setup');
const plan = (page) => setup(page).getByRole('button', { name: 'Make my plan' });
const setupError = (page) => setup(page).locator('.form-error');

/** Waits until it is gone: the page can't be typed in while it closes. */
async function closeSettings(page) {
  const sheet = page.getByRole('dialog', { name: 'Settings' });
  await sheet.getByRole('button', { name: 'Close' }).click();
  await expect(sheet).toBeHidden();
}

async function body(page) {
  await tab(page, 'Progress');
  await page.getByRole('group', { name: 'Progress views' }).getByRole('button', { name: 'Body' }).click();
}

test('setup names and explains each goal', async ({ page }) => {
  await open(page);
  const goal = setup(page).getByLabel('Goal');
  await expect(goal.locator('option')).toHaveText(['Build muscle', 'Get stronger', 'Lose weight', 'Tone up']);
  for (const [name, hint] of [
    ['Get stronger', ''],
    ['Lose weight', 'Same training as Build muscle: lifting helps you keep muscle while you lose weight. Progress shows your pace.'],
    ['Tone up', 'Same training as Build muscle: looking toned means more muscle, less fat, or both. Light weights have no special effect.'],
    ['Build muscle', ''],
  ]) {
    await goal.selectOption(name);
    await expect(page.locator('.plan-tag .tag-sub')).toContainText(`${name} · 60 min`);
    await expect(setup(page).locator('.goal-hint')).toHaveText(hint);
  }
  await goal.selectOption('Tone up');
  await plan(page).click();
  await expect(setup(page).locator('.setup-meta')).toContainText('Tone up · 4 days');
  const s = (await stored(page)).settings;
  expect([s.goal, s.track]).toEqual(['Hypertrophy', 'ToneUp']);
});

test('height is asked with Lose weight only', async ({ page }) => {
  await open(page);
  await expect(setup(page).getByLabel('Height in cm')).toHaveCount(0);
  await setup(page).getByLabel('Goal').selectOption('Lose weight');
  await expect(setup(page)).toContainText('Height is only used to check that losing weight suits you.');
  const height = setup(page).getByLabel('Height in cm');
  await height.fill('20');
  await plan(page).click();
  await expect(setupError(page)).toHaveText('Enter your height in cm, like 175.');
  expect((await stored(page))?.plan).toBeFalsy();
  await height.fill('175');
  await plan(page).click();
  await expect(page.getByRole('heading', { name: 'Weekly volume' })).toBeVisible();
  expect((await stored(page)).settings.height_cm).toBe(175);

  // Another goal later keeps it.
  await makePlan(page, { goal: 'Get stronger' });
  const s = (await stored(page)).settings;
  expect([s.goal, s.track, s.height_cm]).toEqual(['Strength', undefined, 175]);
});

test('height in feet and inches', async ({ page }) => {
  await open(page);
  await setup(page).getByLabel('Goal').selectOption('Lose weight');
  await setup(page).getByRole('button', { name: 'lb, in' }).click();
  const feet = setup(page).getByLabel('Height, feet');
  const inches = setup(page).getByLabel('Height, inches');
  await feet.fill('5');
  // Five feet and nothing more needs a 0: it may be half typed.
  for (const wrong of ['', '14']) {
    await inches.fill(wrong);
    await plan(page).click();
    await expect(setupError(page)).toHaveText('Enter your height in feet and inches, like 5 and 9.');
  }
  await inches.fill('9');

  // What was typed in the other unit is never read as centimetres.
  await setup(page).getByRole('button', { name: 'kg, cm' }).click();
  await expect(setup(page).getByLabel('Height in cm')).toHaveValue('');
  await setup(page).getByRole('button', { name: 'lb, in' }).click();
  await expect(feet).toHaveValue('5');
  await plan(page).click();
  await expect(page.getByRole('heading', { name: 'Weekly volume' })).toBeVisible();
  expect((await stored(page)).settings.height_cm).toBeCloseTo(175.26, 2);
});

test('height typed before a switch of units is left out', async ({ page }) => {
  await open(page);
  await setup(page).getByLabel('Goal').selectOption('Lose weight');
  await setup(page).getByRole('button', { name: 'lb, in' }).click();
  await setup(page).getByLabel('Height, feet').fill('5');
  await setup(page).getByRole('button', { name: 'kg, cm' }).click();
  await plan(page).click();
  await expect(page.getByRole('heading', { name: 'Weekly volume' })).toBeVisible();
  expect((await stored(page)).settings.height_cm).toBeUndefined();
});

test('height in About you, in both units', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await body(page);
  const about = page.locator('.about-you');
  await about.getByLabel('Height in cm').fill('180,5');
  await about.getByLabel('Height in cm').blur();
  await expect.poll(async () => (await stored(page)).settings.height_cm).toBe(180.5);

  await settings(page);
  await setUnits(page, 'lb, in');
  await closeSettings(page);
  await expect(about.getByLabel('Height, feet')).toHaveValue('5');
  await expect(about.getByLabel('Height, inches')).toHaveValue('11.1');
  await about.getByLabel('Height, inches').fill('10');
  await about.getByLabel('Height, inches').blur();
  await expect.poll(async () => (await stored(page)).settings.height_cm).toBeCloseTo(177.8, 2);

  await page.reload();
  await body(page);
  await expect(about.getByLabel('Height, inches')).toHaveValue('10');
  await about.getByLabel('Height, inches').fill('');
  await about.getByLabel('Height, inches').blur();
  await expect(about.locator('.form-error')).toHaveText('Enter your height in feet and inches, like 5 and 9.');
  expect((await stored(page)).settings.height_cm).toBeCloseTo(177.8, 2);
  await about.getByLabel('Height, feet').fill('');
  await about.getByLabel('Height, inches').fill('');
  await about.getByLabel('Height, inches').blur();
  await expect.poll(async () => (await stored(page)).settings.height_cm).toBeUndefined();
  await expect(about.locator('.form-error')).toHaveText('');
});

const card = (page) => page.locator('section.goal-card');
const weighIns = (entries, measure = 'bodyweight') =>
  entries.map(([ago, value], i) => ({ id: `${measure}${i}`, at_ms: Date.now() - ago * DAY, measure, value }));

/** Progress for someone with this goal and these measurements. */
async function progress(page, settings, body = []) {
  await open(page);
  const d = data({ body });
  await seed(page, { ...d, settings: { ...d.settings, height_cm: 180, ...settings } });
  await tab(page, 'Progress');
}

test('the Lose weight card shows weight, pace and lifts', async ({ page }) => {
  await progress(page, { track: 'LoseWeight' }, weighIns([[14, 80], [0, 79]]));
  await expect(card(page).getByRole('heading', { name: 'Lose weight' })).toBeVisible();
  await expect(card(page).locator('.tag-num')).toHaveText('79 kg');
  await expect(card(page)).toContainText('0.5 kg a week down. Steady.');
  await expect(card(page)).toContainText("Lifts: shown once you've done a weighted lift twice lately.");
  // First on the screen.
  await expect(page.locator('main section').first()).toHaveClass(/goal-card/);

  await settings(page);
  await setUnits(page, 'lb, in');
  await closeSettings(page);
  await expect(card(page).locator('.tag-num')).toHaveText('174.2 lb');
  await expect(card(page)).toContainText('1.1 lb a week down. Steady.');
});

test('a measurement added from the card updates it', async ({ page }) => {
  await progress(page, { track: 'LoseWeight', height_cm: undefined });
  await expect(card(page).locator('.tag-num')).toHaveCount(0);
  await expect(card(page)).toContainText('Weigh in a few times over the next 2 to 3 weeks to see your pace.');
  await expect(card(page)).toContainText('Add your height in Body to check that losing weight suits you.');
  await card(page).getByRole('button', { name: 'Add a measurement' }).click();
  await page.getByLabel('Value in kg').fill('81.5');
  await page.getByRole('button', { name: 'Add', exact: true }).click();
  await page.getByRole('group', { name: 'Progress views' }).getByRole('button', { name: 'Overview' }).click();
  await expect(card(page).locator('.tag-num')).toHaveText('81.5 kg');
});

test('the Tone up card shows the waist', async ({ page }) => {
  await progress(page, { track: 'ToneUp' }, weighIns([[40, 85], [0, 82]], 'waist'));
  await expect(card(page).getByRole('heading', { name: 'Tone up' })).toBeVisible();
  await expect(card(page).locator('.tag-num')).toHaveText('82 cm');
  await expect(card(page)).toContainText('waist, 3 cm down since');
});

test('no weight or pace for someone under 18 or already light', async ({ page }) => {
  const entries = weighIns([[14, 54], [0, 53]]);
  await progress(page, { track: 'LoseWeight', height_cm: 170 }, entries);
  await expect(card(page)).toContainText('Your weight is already low for your height. Talk to a doctor before losing more.');
  await expect(card(page)).not.toContainText(/\d+ kg|a week/);
  await progress(page, { track: 'LoseWeight', born: new Date().getFullYear() - 16 }, entries);
  await expect(card(page)).toContainText("You're young to be cutting weight on your own. Talk to a doctor first.");
  await expect(card(page)).not.toContainText(/\d+ kg|a week/);
});

test('the existing goals have no card', async ({ page }) => {
  for (const goal of ['Hypertrophy', 'Strength']) {
    await progress(page, { goal }, weighIns([[14, 80], [0, 79]]));
    await expect(page.getByRole('group', { name: 'Progress views' })).toBeVisible();
    await expect(card(page)).toHaveCount(0);
  }
});

test('the card and the setup fit a small screen and pass axe', async ({ page, browserName }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await progress(page, { track: 'LoseWeight', units: 'Imperial', height_cm: undefined }, weighIns([[14, 82], [0, 79]]));
  const fits = () => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
  await expect(card(page)).toContainText("That's fast");
  expect(await fits()).toBe(true);
  const axe = async () => (await new AxeBuilder({ page }).analyze()).violations.map((v) => v.id);
  if (browserName === 'chromium') expect(await axe()).toEqual([]);
  await seed(page, data({ plan: null }));
  await tab(page, 'Program');
  await setup(page).getByLabel('Goal').selectOption('Lose weight');
  expect(await fits()).toBe(true);
  if (browserName === 'chromium') expect(await axe()).toEqual([]);
});
