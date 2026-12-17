import AxeBuilder from '@axe-core/playwright';
import { test, expect, open, tab, settings, makePlan, stored, seed, startSession, logSet, stubDemos, DAY } from './helpers.js';

/** Waits for running animations to end (infinite ones, like the shimmer, are skipped).
    One cancelled because its element left the page counts as ended. */
const settle = (page) =>
  page.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter((a) => a.effect.getComputedTiming().endTime !== Infinity)
        .map((a) => a.finished.catch(() => {})),
    ),
  );

/** WCAG contrast ratio between an element's text colour and its background. */
const contrast = (page, selector) =>
  page.locator(selector).first().evaluate((el) => {
    const rgb = (c) => c.match(/[\d.]+/g).slice(0, 3).map(Number);
    const channel = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    const lum = ([r, g, b]) => 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
    const style = getComputedStyle(el);
    const [a, b] = [lum(rgb(style.color)), lum(rgb(style.backgroundColor))];
    return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
  });

test.describe('accessibility (Chromium)', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'axe scan runs once, in Chromium');

  for (const scheme of ['light', 'dark']) {
    test(`no WCAG 2.1 AA violations in ${scheme} mode`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await page.clock.install();
      await stubDemos(page);
      await open(page);
      await makePlan(page, { days: 2, minutes: 45 });
      const found = [];
      const scan = async (where) => {
        await settle(page);
        const { violations } = await new AxeBuilder({ page })
          .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
          .analyze();
        for (const v of violations) {
          found.push(`${where}: ${v.id} on ${v.nodes.map((n) => n.target.join(' ')).slice(0, 3).join(' | ')}`);
        }
      };
      await scan('plan');
      await page.locator('ul.ex button.ex-open').first().click();
      await scan('exercise sheet from the plan');
      await page.locator('dialog[open]').getByRole('button', { name: 'Close' }).click();
      await page.getByRole('button', { name: 'Edit', exact: true }).click();
      await page.getByRole('button', { name: 'More options' }).click();
      await page.getByLabel('Knees').check();
      await page.getByLabel('Chest', { exact: true }).check();
      await scan('setup with focus and spared joints');
      await page.getByRole('button', { name: 'Hide' }).click();
      await page.getByRole('button', { name: /^Swap / }).first().click();
      await scan('swap sheet');
      await page.getByRole('dialog', { name: 'Swap exercise' }).getByRole('button', { name: 'Close' }).click();
      await tab(page, 'Today');
      await page.getByRole('button', { name: 'Start workout' }).click();
      const check = page.getByRole('dialog', { name: 'How do you feel?' });
      await check.getByRole('button', { name: 'Poor' }).click();
      await check.getByRole('button', { name: 'Low' }).click();
      await scan('readiness check');
      await check.getByRole('button', { name: 'Start workout' }).click();
      await scan('workout, warm-up');
      await page.getByRole('button', { name: 'Warm-up done' }).click();
      await logSet(page, 0, { kg: 60, reps: 8, rir: 2 });
      const rested = await page.evaluate(() => Date.now());
      await scan('workout, resting');
      // axe skips symbols like ✓, so check the ticked state by hand (WCAG 1.4.11: 3:1).
      expect(await contrast(page, '.set.done .tick')).toBeGreaterThanOrEqual(3);
      // Just past the 2:00 rest, inside the 3 s of GO, however long the scan took.
      await page.clock.fastForward(rested + 121_000 - (await page.evaluate(() => Date.now())));
      await expect(page.locator('section.wk-tag.go')).toBeVisible();
      await scan('workout, rest over');
      await page.getByRole('button', { name: /^Set 2,/ }).first().click();
      await scan('set type sheet');
      await page.getByRole('dialog', { name: 'Set type' }).getByRole('button', { name: 'Close' }).click();
      await page.getByRole('button', { name: /^Options for/ }).first().click();
      await scan('exercise options sheet');
      await page.getByRole('dialog', { name: 'Exercise options' }).getByRole('button', { name: 'Close' }).click();
      await page.locator('summary', { hasText: 'Why these numbers?' }).click();
      await page.getByRole('button', { name: 'How to do it' }).click();
      await scan('exercise sheet in a workout');
      await page.locator('dialog[open]').getByRole('button', { name: 'Close' }).click();
      await page.locator('main section.ex-card.folded button.ex-line').first().click();
      await scan('workout, second exercise open');
      await page.getByRole('button', { name: 'Minimise workout' }).click();
      await scan('workout minimised');
      await page.locator('.wk-mini').click();
      await page.getByRole('button', { name: 'Finish workout' }).click();
      await expect(page.locator('section.summary .tag')).toBeVisible();
      await scan('workout summary');
      await tab(page, 'Progress');
      await scan('progress overview');
      await page.getByRole('button', { name: /^Edit / }).first().click();
      await scan('edit workout sheet');
      await page.getByRole('dialog', { name: 'Edit workout' }).getByRole('button', { name: 'Close' }).click();
      await page.getByRole('button', { name: 'Lifts', exact: true }).click();
      await page.locator('button.lift').first().click();
      await scan('lift page');
      await page.getByRole('button', { name: 'How to do it' }).click();
      await scan('exercise sheet with history');
      await page.locator('dialog[open]').getByRole('button', { name: 'Close' }).click();
      await page.getByRole('button', { name: 'Body', exact: true }).click();
      for (const kg of ['80.5', '80']) {
        await page.getByLabel('Value in kg').fill(kg);
        await page.getByRole('button', { name: 'Add', exact: true }).click();
      }
      await scan('body');
      await settings(page);
      const backup = JSON.stringify(await stored(page));
      await page.locator('input[type=file]').setInputFiles({ name: 'b.json', mimeType: 'application/json', buffer: Buffer.from(backup) });
      await expect(page.getByRole('button', { name: 'Replace' })).toBeVisible();
      await scan('data');
      expect(found).toEqual([]);
    });
  }

  test('keyboard reaches export and import', async ({ page }) => {
    await open(page);
    await settings(page);
    const reached = [];
    for (let i = 0; i < 12; i++) {
      await page.keyboard.press('Tab');
      reached.push(await page.evaluate(() => {
        const el = document.activeElement;
        return el.type === 'file' ? 'file input' : el.textContent.trim();
      }));
    }
    expect(reached).toContain('Export backup');
    expect(reached).toContain('file input');
  });
});

test('no sideways scrolling or clipped entries from 320 px to desktop', async ({ page }) => {
  await open(page);
  await makePlan(page, { days: 6 });
  await startSession(page, 'Push A');
  await logSet(page, 0, { kg: 102.5, reps: 10, rir: 2 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await startSession(page, 'Pull A');
  await page.getByLabel('Weight in kg').first().fill('102.5');
  for (const width of [320, 360, 390, 768, 1280]) {
    await page.setViewportSize({ width, height: 800 });
    for (const name of ['Program', 'Today', 'Progress', 'Coach', 'Settings']) {
      if (name === 'Settings') await settings(page);
      else await tab(page, name);
      const overflow = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
      );
      expect(overflow, `${name} at ${width}px`).toBeLessThanOrEqual(0);
    }
    await tab(page, 'Today');
    await page.locator('.wk-mini').click();
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(overflow, `workout at ${width}px`).toBeLessThanOrEqual(0);
    const clipped = await page.getByLabel('Weight in kg').first().evaluate((el) => el.scrollWidth > el.clientWidth);
    expect(clipped, `"102.5" clipped at ${width}px`).toBe(false);
    // The options button stays on the exercise's title row.
    const head = page.locator('main section.ex-card .ex-head').first();
    const [title, more] = await Promise.all([
      head.locator('h3').boundingBox(),
      head.getByRole('button', { name: /^Options for/ }).boundingBox(),
    ]);
    expect(more.y, `options button wrapped at ${width}px`).toBeLessThan(title.y + title.height);
  }
});

test.describe('performance (Chromium, phone-speed CPU)', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'CPU throttling needs Chromium');

  test('two years of history stays fast and fits in storage', async ({ page }) => {
    await open(page);
    await makePlan(page);
    const saved = await stored(page);
    const now = await page.evaluate(() => Date.now());
    const workouts = 416; // 4 a week for 2 years
    const logs = Array.from({ length: workouts }, (_, i) => {
      const s = saved.plan.sessions[i % 4];
      return {
        started_ms: Math.round(now - (workouts - i) * 1.75 * DAY),
        session_index: i % 4,
        session_name: s.name,
        exercises: s.exercises.map((pe) => ({
          planned: pe,
          sets: Array.from({ length: pe.sets }, () => ({ weight_kg: 40 + (i % 50) * 1.25, reps: 8, rir: 2, done: true })),
        })),
      };
    });
    const big = { ...saved, logs };
    const chars = JSON.stringify(big).length;
    await seed(page, big);

    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Emulation.setCPUThrottlingRate', { rate: 4 });

    const t0 = Date.now();
    await page.reload();
    await expect(page.locator('nav.tabs button')).toHaveCount(4);
    const loadMs = Date.now() - t0;

    await startSession(page, 'Upper A');
    const keystrokeMs = await page.evaluate(async () => {
      const input = document.querySelector('input[aria-label="Weight in kg"]');
      const nextTask = () => new Promise((r) => { const c = new MessageChannel(); c.port1.onmessage = r; c.port2.postMessage(0); });
      const start = performance.now();
      for (let i = 0; i < 20; i++) {
        input.value = String(50 + i);
        input.dispatchEvent(new Event('input', { bubbles: true }));
        await nextTask();
      }
      return (performance.now() - start) / 20;
    });
    expect((await stored(page)).active.exercises[0].sets[0].weight_kg).toBe(69);

    const t1 = Date.now();
    await tab(page, 'Progress');
    await expect(page.locator('ul.workouts li').first()).toBeVisible();
    const progressMs = Date.now() - t1;

    const perWorkout = chars / workouts;
    console.log(JSON.stringify({ workouts, storedKB: Math.round(chars / 1024), loadMs, keystrokeMs: Math.round(keystrokeMs), progressMs, workoutsThatFitIn5MB: Math.floor(5_000_000 / perWorkout) }));
    expect(keystrokeMs, 'save cost per keystroke').toBeLessThan(50);
    expect(progressMs).toBeLessThan(2_000);
    expect(chars, 'two years must leave room in the ~5 MB storage quota').toBeLessThan(2_500_000);
  });
});

test.describe('motion', () => {
  /** Ticks every set in the session, so the workout is complete. Only the
   *  open exercise shows its sets; ticking its last one opens the next. */
  async function finishAll(page) {
    let rows = 0;
    for (;;) {
      const next = await page
        .getByRole('button', { name: 'Mark set done' })
        .evaluateAll((els) => els.findIndex((el) => el.getAttribute('aria-pressed') === 'false'));
      if (next < 0) return rows;
      await logSet(page, next, { kg: 20, reps: 10 });
      rows++;
    }
  }

  test('a finished workout gets a shimmer and confetti that screen readers skip', async ({ page }) => {
    await open(page);
    await makePlan(page, { days: 2, minutes: 45 });
    await startSession(page, 'Full Body A');
    await finishAll(page);
    const finish = page.getByRole('button', { name: 'Finish workout' });
    await expect(finish).toHaveClass(/shimmer/);
    await finish.click();
    await expect(page.locator('.confetti')).toHaveAttribute('aria-hidden', 'true');
    await expect(page.locator('.confetti i')).toHaveCount(48);
  });

  test('reduced motion: no confetti or shimmer, and numbers show straight away', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await open(page);
    await makePlan(page, { days: 2, minutes: 45 });
    await startSession(page, 'Full Body A');
    const rows = await finishAll(page);
    const finish = page.getByRole('button', { name: 'Finish workout' });
    await expect(finish).toHaveClass(/shimmer/);
    expect(await finish.evaluate((el) => getComputedStyle(el, '::after').display)).toBe('none');
    await finish.click();
    await expect(page.locator('section.summary')).toBeVisible();
    await expect(page.locator('.confetti')).toHaveCount(0);
    await expect(page.locator('.summary-line')).toContainText(`${rows} sets`);
  });
});
