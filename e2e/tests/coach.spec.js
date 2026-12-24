import AxeBuilder from '@axe-core/playwright';
import { test, expect, open, tab, makePlan, startSession, logSet, stored } from './helpers.js';
import { CODE, sse, fakeCoach, saveCode, ask } from './fake-server.js';

// Playwright cannot route requests that pass through a service worker (WebKit
// sends them on to the real server), so these tests run without one.
test.use({ serviceWorkers: 'block' });
// These tests use the older /coach path: the fake answers /agent with 404, as
// a Worker from before /agent does, and the browser logs that.
test.use({ allowedErrors: [/status of 404/] });

const coachCode = (page) => page.evaluate(() => localStorage.getItem('gym-trainer-coach-code'));

test('asks for the access code once, keeps it out of backups, and can forget it', async ({ page }) => {
  await fakeCoach(page);
  await open(page);
  await tab(page, 'Coach');
  await expect(page.getByRole('heading', { name: 'Coach access' })).toBeVisible();
  await saveCode(page);
  expect(await coachCode(page)).toBe(CODE);
  expect(JSON.stringify(await stored(page))).not.toContain(CODE);
  await page.reload();
  await tab(page, 'Coach');
  await expect(page.getByRole('heading', { name: 'Coach', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Forget access code' }).click();
  await expect(page.getByRole('heading', { name: 'Coach access' })).toBeVisible();
  expect(await coachCode(page)).toBeNull();
});

test('a question goes out with the code and training data, and the answer streams in', async ({ page }) => {
  const calls = await fakeCoach(page, () => ({
    body: sse('Three sets ', 'hit your range.\n', '- Keep 1 to 3 in reserve\n', '- Add a rep next time'),
  }));
  await open(page);
  await makePlan(page);
  await saveCode(page);
  await expect(page.getByRole('button', { name: 'Send' })).toBeDisabled();
  await ask(page, 'Why 3 sets of bench?');
  const answer = page.locator('.bubble.coach').last();
  await expect(answer.locator('p')).toHaveText('Three sets hit your range.');
  await expect(answer.locator('li')).toHaveText(['Keep 1 to 3 in reserve', 'Add a rep next time']);
  await expect(page.locator('.bubble.user')).toHaveText('Why 3 sets of bench?');
  await expect(page.getByLabel('Your question')).toHaveValue('');

  expect(calls).toHaveLength(1);
  expect(calls[0].headers['x-coach-code']).toBe(CODE);
  expect(calls[0].body.mode).toBe('chat');
  expect(calls[0].body.messages).toEqual([{ role: 'user', content: 'Why 3 sets of bench?' }]);
  expect(calls[0].body.context).toContain('Upper A (next up):');
  expect(calls[0].body.context).toContain('10 to 20 hard sets per muscle per week');

  // A follow-up carries the conversation so far.
  await ask(page, 'And for squats?');
  await expect(page.locator('.bubble.coach:not(.thinking)')).toHaveCount(2);
  expect(calls[1].body.messages.map((m) => m.role)).toEqual(['user', 'assistant', 'user']);
});

test('workout review from the summary, weekly check-in from Progress', async ({ page }) => {
  const calls = await fakeCoach(page);
  await open(page);
  await makePlan(page);
  await saveCode(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8, rir: 2 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await page.getByRole('button', { name: 'Ask the coach for a review' }).click();
  await expect(page.locator('nav.tabs button.active')).toHaveText('Coach');
  await expect(page.locator('.bubble.coach')).toHaveText('Good work.');
  expect(calls[0].body.mode).toBe('review');
  expect(calls[0].body.context).toContain('- Bench Press: 60 kg x 8 (2 in reserve)');

  await tab(page, 'Progress');
  await page.getByRole('button', { name: 'Weekly check-in with the coach' }).click();
  await expect(page.locator('.bubble.coach:not(.thinking)')).toHaveCount(2);
  expect(calls[1].body.mode).toBe('checkin');
  expect(calls[1].body.context).toContain('## Last 7 days\n1 workouts.');
});

test.describe('failures', () => {
  // The browser logs failed requests; those are expected here.
  test.use({ allowedErrors: [/Failed to load resource|Fetch API cannot load/] });

  test('each failure explains itself and the coach keeps working', async ({ page }) => {
    const replies = [{ status: 401 }, { status: 429 }, { abort: true }, { body: sse('') }, {}];
    await fakeCoach(page, (n) => replies[n - 1]);
    await open(page);
    await saveCode(page);
    const lastError = () => page.locator('.bubble.error').last();
    await ask(page, 'one');
    await expect(lastError()).toContainText('The access code was not accepted. Tap Forget access code and enter it again.');
    await ask(page, 'two');
    await expect(lastError()).toContainText("That's a lot of questions in a minute. Try again shortly.");
    await ask(page, 'three');
    await expect(lastError()).toContainText("The coach needs an internet connection. Try again when you're online.");
    await ask(page, 'four');
    await expect(lastError()).toContainText('The coach sent an empty reply. Try again.');
    await ask(page, 'five');
    await expect(page.locator('.bubble.coach')).toHaveText(['Good work.']);
    await expect(page.locator('.bubble.error')).toHaveCount(4);
  });
});

test('a reply is shown as text and never run as HTML', async ({ page }) => {
  await fakeCoach(page, () => ({ body: sse('<img src=x onerror="window.__pwned=1"> done') }));
  await open(page);
  await saveCode(page);
  await ask(page, 'hello');
  await expect(page.locator('.bubble.coach')).toContainText('<img src=x');
  expect(await page.locator('main img').count()).toBe(0);
  expect(await page.evaluate(() => window.__pwned)).toBeUndefined();
});

test.describe('accessibility (Chromium)', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'axe scan runs once, in Chromium');
  test.use({ allowedErrors: [/Failed to load resource/] });

  for (const scheme of ['light', 'dark']) {
    test(`coach screens pass axe in ${scheme} mode`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await fakeCoach(page, (n) => (n === 1 ? { body: sse('Fine.\n- One\n- Two') } : { status: 429 }));
      await open(page);
      await tab(page, 'Coach');
      const scan = async () =>
        (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze()).violations.map(
          (v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).slice(0, 3).join(' | ')}`,
        );
      expect(await scan(), 'access code form').toEqual([]);
      await saveCode(page);
      await ask(page, 'hello');
      await expect(page.locator('.bubble.coach li')).toHaveCount(2);
      await ask(page, 'again');
      await expect(page.locator('.bubble.error')).toBeVisible();
      expect(await scan(), 'conversation').toEqual([]);
    });
  }
});
