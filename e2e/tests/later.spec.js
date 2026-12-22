import AxeBuilder from '@axe-core/playwright';
import { test, expect, open, makePlan, stored, startSession, logSet } from './helpers.js';

// "Later": the station is taken, so the open exercise waits behind the next
// one with a set still to do, and that one opens.
const names = (page) => page.locator('main section.ex-card h3');
const later = (page) => page.getByRole('button', { name: 'Later', exact: true });
const order = async (page) => (await stored(page)).active.exercises.map((e) => e.planned.exercise_id);

test.beforeEach(async ({ page }) => {
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
});

test('Later puts the open exercise after the next one, which opens', async ({ page }) => {
  const first = await names(page).allTextContents();
  const before = await order(page);
  await later(page).click();
  await expect(names(page).nth(0)).toHaveText(first[1]);
  await expect(names(page).nth(1)).toHaveText(first[0]);
  await expect(page.getByRole('button', { name: `Options for ${first[1]}` })).toBeVisible();
  await expect(page.locator('section.wk-tag h2')).toHaveText(first[1]);
  await expect(page.locator('section.wk-tag .tag-sub')).toHaveText(/^Set 1 of \d+$/);
  expect(await order(page)).toEqual([before[1], before[0], ...before.slice(2)]);
});

test('Later passes over a finished exercise', async ({ page }) => {
  const first = await names(page).allTextContents();
  // Do every set of the second exercise first.
  await page.getByRole('button', { name: new RegExp(`^${first[1]}: `) }).click();
  const sets = await page.getByRole('button', { name: 'Mark set done' }).count();
  for (let i = 0; i < sets; i++) await logSet(page, i, {});
  await expect(page.getByRole('button', { name: `Options for ${first[0]}` })).toBeVisible();
  await later(page).click();
  await expect(names(page)).toHaveText([first[1], first[2], first[0], ...first.slice(3)]);
  await expect(page.getByRole('button', { name: `Options for ${first[2]}` })).toBeVisible();
});

test('the last exercise still to do has no Later', async ({ page }) => {
  const first = await names(page).allTextContents();
  const last = first.at(-1);
  await page.getByRole('button', { name: new RegExp(`^${last}: `) }).click();
  await expect(page.getByRole('button', { name: `Options for ${last}` })).toBeVisible();
  await expect(later(page)).toHaveCount(0);
});

test('at 320 px Later fits the card without sideways scrolling', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await expect(later(page)).toBeVisible();
  // Measured at once: the page may still be scrolling the card into view.
  const [card, add, button] = await page.locator('main section.ex-card.current').evaluate((el) =>
    [el, ...el.querySelectorAll('.ex-foot button')].map((e) => e.getBoundingClientRect().toJSON()),
  );
  expect(button.right).toBeLessThanOrEqual(card.right);
  // Right beside "+ Add set", the same size.
  expect([button.top, button.height, button.left - add.right]).toEqual([add.top, add.height, 8]);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
});

test.describe('accessibility (Chromium)', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'axe scan runs once, in Chromium');
  for (const scheme of ['light', 'dark']) {
    test(`Later passes axe in ${scheme} mode`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await expect(later(page)).toBeVisible();
      const scan = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
      expect(scan.violations.map((v) => v.id)).toEqual([]);
    });
  }
});
