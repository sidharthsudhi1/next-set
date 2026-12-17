import { test, expect, open, tab, makePlan, startSession, logSet, stubDemos } from './helpers.js';

// Any exercise, wherever it is named, opens one sheet: how to do it, the
// dose and next target from the plan, and the lift's history.

const sheet = (page, name) => page.getByRole('dialog', { name });

/** The exercise's name in a row, without the muscle beside it. */
const rowName = (row) => row.locator('.ex-name').evaluate((el) => el.firstChild.textContent.trim());

test('an exercise in the plan opens how to do it, with its dose and next target', async ({ page }) => {
  await stubDemos(page);
  await open(page);
  await makePlan(page);
  await page.locator('section.card', { has: page.locator('h3', { hasText: 'Upper A' }) })
    .getByRole('button', { name: /^Bench Press/ }).click();
  const how = sheet(page, 'Bench Press');
  await expect(how).toBeVisible();
  await expect(how.locator('.ex-top')).toContainText('Chest');
  await expect(how.locator('.ex-top')).toContainText('Barbell');
  await expect(how.locator('.load-note')).toHaveText('Total weight, bar included.');
  await expect(how.locator('ol.how-steps li')).toHaveCount(3);
  await expect(how.locator('ol.how-steps li').first()).toContainText('shoulder blades');
  await expect(how.locator('.how-facts')).toContainText('Chest');
  // The plan's dose, and the next target: no history and no bodyweight, so pick a weight.
  await expect(how.locator('section.ex-plan h3')).toHaveText('In your plan');
  await expect(how.locator('.plan-dose')).toHaveText(/^\d sets × \d+–\d+ reps · \d–\d reps in reserve · rest \d/);
  await expect(how.locator('.plan-next')).toContainText('pick a weight');
  // Nothing done yet, so no history.
  await expect(how.locator('section.ex-history')).toHaveCount(0);
  // The demo plays in the sheet and stops when it closes.
  const video = how.locator('iframe[title="Bench Press demo"]');
  await expect(video).toHaveCount(1);
  await how.getByRole('button', { name: 'Close' }).click();
  await expect(video).toHaveCount(0);
  await expect(how).toBeHidden();
});

test('Today\'s sessions open the sheet too, the other sessions behind Show exercises', async ({ page }) => {
  await stubDemos(page);
  await open(page);
  await makePlan(page);
  await tab(page, 'Today');
  const next = page.locator('main section.next');
  await next.getByRole('button', { name: /^Bench Press/ }).click();
  await expect(sheet(page, 'Bench Press').locator('.plan-next')).toContainText('pick a weight');
  await sheet(page, 'Bench Press').getByRole('button', { name: 'Close' }).click();

  const other = page.locator('main section.session-row').first();
  await expect(other.locator('ul.preview')).toBeHidden();
  await other.locator('summary', { hasText: 'Show exercises' }).click();
  const row = other.locator('ul.preview li button').first();
  await expect(row).toBeVisible();
  const name = await rowName(row);
  await row.click();
  await expect(sheet(page, name).locator('ol.how-steps li').first()).toBeVisible();
  await expect(sheet(page, name).locator('section.ex-plan')).toHaveCount(1);
});

test('after a workout the sheet shows last time and the best, and leads to the lift\'s page', async ({ page }) => {
  await stubDemos(page);
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 80, reps: 8, rir: 2 });
  await page.getByRole('button', { name: 'Finish workout' }).click();

  await tab(page, 'Program');
  await page.getByRole('button', { name: /^Bench Press/ }).first().click();
  const how = sheet(page, 'Bench Press');
  await expect(how.locator('.plan-next')).toContainText('80 kg');
  const history = how.locator('section.ex-history');
  await expect(history.locator('h3')).toHaveText('Your history');
  await expect(history).toContainText('80 kg × 8');
  // 80 kg for 8 with 2 more in reserve: about 107 kg for one.
  await expect(history).toContainText('107 kg');
  await history.getByRole('button', { name: 'See progress' }).click();
  await expect(how).toBeHidden();
  await expect(page.locator('nav.tabs button[aria-current="page"]')).toHaveText('Progress');
  await expect(page.locator('section.lift-page h2')).toHaveText('Bench Press');

  // The lift's page opens the sheet again, without a link back to itself.
  await page.getByRole('button', { name: 'How to do it' }).click();
  await expect(how.locator('ol.how-steps li')).toHaveCount(3);
  await expect(how.locator('section.ex-history')).toContainText('80 kg × 8');
  await expect(how.getByRole('button', { name: 'See progress' })).toHaveCount(0);
  await expect(how.locator('section.ex-plan')).toHaveCount(0);
});

test('the sheet fits a 320 px phone', async ({ page }) => {
  await stubDemos(page);
  await page.setViewportSize({ width: 320, height: 640 });
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 102.5, reps: 10, rir: 2 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await tab(page, 'Program');
  await page.getByRole('button', { name: /^Bench Press/ }).first().click();
  const panel = sheet(page, 'Bench Press').locator('.sheet-panel');
  await expect(panel.locator('section.ex-history')).toBeVisible();
  expect(await panel.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  await sheet(page, 'Bench Press').getByRole('button', { name: 'Close' }).click();
  await tab(page, 'Today');
  await page.locator('section.summary').getByRole('button', { name: 'Done' }).click();
  await page.locator('main section.session-row summary').first().click();
  await expect(page.locator('main section.session-row ul.preview').first()).toBeVisible();
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
});
