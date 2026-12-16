import { test, expect, open, tab, resume, makePlan, startSession, logSet, stored } from './helpers.js';

// The page clock is faked, so minutes of rest run in milliseconds.
test.beforeEach(async ({ page }) => {
  await page.clock.install({ time: new Date('2026-12-01T10:00:00') });
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
});

// The workout's Tag: heading, big number, line under it.
const tag = (page) => page.locator('section.wk-tag');
const big = (page) => tag(page).locator('.tag-num');

test('the Tag counts down the rest, takes −15/+15 s, shows GO, then the next set', async ({ page }) => {
  await logSet(page, 0, { kg: 60, reps: 8 });
  await expect(tag(page).locator('h2')).toHaveText('Rest');
  await expect(big(page)).toHaveText('2:00');
  await expect(tag(page).locator('.tag-sub')).toHaveText(/^Next: Bench Press, set 2 of 3 · /);
  await page.clock.fastForward(30_000);
  await expect(big(page)).toHaveText('1:30');
  await page.getByRole('button', { name: '+15 s' }).click();
  await expect(big(page)).toHaveText('1:45');
  await page.getByRole('button', { name: '−15 s' }).click();
  await page.getByRole('button', { name: '−15 s' }).click();
  await expect(big(page)).toHaveText('1:15');
  await page.clock.fastForward(76_000);
  await expect(big(page)).toHaveText('GO');
  await expect(tag(page)).toHaveClass(/go/);
  await expect(tag(page).locator('[aria-live]')).toContainText('Rest over.');
  // A moment later the Tag shows the set to do.
  await page.clock.fastForward(3_500);
  await expect(tag(page).locator('h2')).toHaveText('Bench Press');
  await expect(tag(page).locator('.tag-sub')).toHaveText('Set 2 of 3');
});

test('Skip rest goes straight to the next set', async ({ page }) => {
  await logSet(page, 0, { kg: 60, reps: 8 });
  // A first session: the next set has no weight until one is entered.
  await page.getByRole('button', { name: 'Skip rest' }).click();
  await expect(tag(page).locator('h2')).toHaveText('Bench Press');
  await expect(big(page)).toHaveText('6 reps');
  await page.getByLabel('Weight in kg').nth(1).fill('60');
  await expect(big(page)).toHaveText('60 kg × 6');
});

test('isolation exercises rest 90 s', async ({ page }) => {
  const lateral = page.locator('main section.card', { hasText: 'Dumbbell Lateral Raise' });
  await lateral.locator('button.ex-line').click();
  await lateral.getByLabel('Reps', { exact: true }).first().fill('12');
  await lateral.getByRole('button', { name: 'Mark set done' }).first().click();
  await expect(big(page)).toHaveText('1:30');
});

test('a new set restarts the countdown', async ({ page }) => {
  await logSet(page, 0, { kg: 60, reps: 8 });
  await page.clock.fastForward(100_000);
  await logSet(page, 1, { kg: 60, reps: 8 });
  await expect(big(page)).toHaveText('2:00');
});

test('keeps time behind the bar and while the phone sleeps', async ({ page }) => {
  await logSet(page, 0, { kg: 60, reps: 8 });
  const logged = await page.evaluate(() => Date.now());
  await tab(page, 'Progress');
  const bar = page.locator('.wk-mini');
  await expect(bar).toContainText('Rest 2:00');
  await expect(bar).toContainText('Upper A');
  // A sleeping phone pauses timers; the countdown is based on the clock, not ticks.
  // Asleep for 89 s after the set, however long the steps before took.
  await page.clock.pauseAt(logged + 89_000);
  await page.clock.resume();
  await page.clock.fastForward(1_000);
  await expect(bar).toContainText(/Rest 0:(2[0-9]|30)/);
  await resume(page);
  await expect(big(page)).toHaveText(/^0:(2[0-9]|30)$/);
});

test('finishing the workout stops the timer', async ({ page }) => {
  await logSet(page, 0, { kg: 60, reps: 8 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await expect(page.locator('.wk-mini')).toHaveCount(0);
  await expect(page.locator('section.summary')).toBeVisible();
});

test.describe('rest alerts', () => {
  test('beeps and buzzes once when rest ends where vibration exists', async ({ page }) => {
    await page.evaluate(() => {
      window.__buzz = [];
      window.__beeps = 0;
      navigator.vibrate = (ms) => (window.__buzz.push(ms), true);
      window.gtAlerts.beep = () => window.__beeps++;
    });
    await logSet(page, 0, { kg: 60, reps: 8 });
    await page.clock.fastForward(121_000);
    await expect(big(page)).toHaveText('GO');
    await page.clock.fastForward(10_000);
    expect(await page.evaluate(() => window.__buzz)).toEqual([400]);
    expect(await page.evaluate(() => window.__beeps)).toBe(1);
  });

  test('keeps working where vibration does not exist (iPhone)', async ({ page }) => {
    await page.evaluate(() => {
      delete Navigator.prototype.vibrate;
      delete navigator.vibrate;
    });
    expect(await page.evaluate(() => typeof navigator.vibrate)).toBe('undefined');
    await logSet(page, 0, { kg: 60, reps: 8 });
    await page.clock.fastForward(121_000);
    await expect(big(page)).toHaveText('GO');
    // The app must still respond normally afterwards.
    await logSet(page, 1, { kg: 60, reps: 7 });
    await expect(big(page)).toHaveText('2:00');
    await page.getByLabel('Weight in kg').nth(2).fill('57.5');
    await expect(page.getByLabel('Weight in kg').nth(2)).toHaveValue('57.5');
    await page.getByRole('button', { name: 'Finish workout' }).click();
    await page.getByRole('button', { name: 'Done' }).click();
    await expect(page.locator('section.next h2')).toContainText('Lower A');
  });
});

test('the ring in the bar shows the share of the rest that is left', async ({ page }) => {
  await logSet(page, 0, { kg: 60, reps: 8 });
  await page.getByRole('button', { name: 'Minimise workout' }).click();
  const fill = page.locator('.wk-mini .ring-fill');
  const share = () => fill.evaluate((el) => parseFloat(el.style.strokeDasharray) / (2 * Math.PI * 45));
  await expect.poll(share).toBeCloseTo(1, 1);
  await page.clock.fastForward(60_000);
  await expect.poll(share).toBeCloseTo(0.5, 1);
});

test('finishing saves how long the workout took, warm-up included, and history shows it', async ({ page }) => {
  await logSet(page, 0, { kg: 60, reps: 8 });
  await page.clock.fastForward(47 * 60_000 + 40_000);
  await page.getByRole('button', { name: 'Finish workout' }).click();
  const saved = (await stored(page)).logs[0];
  expect(Math.round((saved.ended_ms - saved.started_ms) / 60_000)).toBe(48);
  await expect(page.locator('section.summary')).toContainText('48 min');
  await page.getByRole('button', { name: 'Done' }).click();
  await tab(page, 'Progress');
  await expect(page.locator('ul.workouts li .muted').first()).toContainText('· 48 min ·');
});
