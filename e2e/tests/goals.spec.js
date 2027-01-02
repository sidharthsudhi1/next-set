import { test, expect, open, tab, settings, setUnits, makePlan, stored } from './helpers.js';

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
  await inches.fill('14');
  await plan(page).click();
  await expect(setupError(page)).toHaveText('Enter your height in feet and inches, like 5 and 9.');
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
  await about.getByLabel('Height, feet').fill('');
  await about.getByLabel('Height, inches').fill('');
  await about.getByLabel('Height, inches').blur();
  await expect.poll(async () => (await stored(page)).settings.height_cm).toBeUndefined();
  await expect(about.locator('.form-error')).toHaveText('');
});
