import AxeBuilder from '@axe-core/playwright';
import { test, expect, open, tab, makePlan, stored, seed, workout } from './helpers.js';
import { sse, fakeCoach, saveCode, ask, agentRoute, agentText, agentPass } from './fake-server.js';

// Playwright cannot route requests that pass through a service worker.
test.use({ serviceWorkers: 'block' });
// Most of these use the older /coach path: the fake answers /agent with 404.
test.use({ allowedErrors: [/status of 404/] });

const tag = (page) => page.locator('section.tag');
const sheet = (page) => page.locator('dialog.sheet.review');
const rows = (page) => page.locator('ul.jobs:not(.noticed) button');
const proposal = (text, change) => ({ body: sse(`${text}\n`, `<change>${JSON.stringify(change)}</change>`) });
const chatHeading = (page) => page.getByRole('heading', { name: 'Chat', exact: true });
const back = (page) => page.locator('main').getByRole('button', { name: 'Coach', exact: true });

test('the desk: the three rows say what they will look at, and why one is off', async ({ page }) => {
  await fakeCoach(page);
  await open(page);
  await saveCode(page);
  // No plan, no workouts.
  await expect(rows(page).nth(0)).toContainText('Weekly check-in');
  await expect(rows(page).nth(1)).toContainText('Log a workout first');
  await expect(rows(page).nth(1)).toBeDisabled();
  await expect(rows(page).nth(2)).toContainText('Set up your plan first');
  await expect(rows(page).nth(2)).toBeDisabled();
  // No chat yet: the explainer, and no Tag.
  await expect(page.locator('.desk')).toContainText('Sees your plan, workouts and past chats.');
  await expect(tag(page)).toHaveCount(0);
});

test('the rows name the week so far, the last workout and the next session', async ({ page }) => {
  await fakeCoach(page);
  await open(page);
  await makePlan(page);
  // Seeded before the code is saved, so no backup is under way at the reload.
  const saved = await stored(page);
  saved.logs = [workout(Date.now() - 60_000, [['bench-press', [[60, 8, 2]]]], 'Upper B')];
  saved.next_session = 1;
  await seed(page, saved);
  await saveCode(page);
  await expect(rows(page).nth(0)).toContainText('1 of 4 sessions done');
  await expect(rows(page).nth(1)).toContainText('Upper B, today');
  await expect(rows(page).nth(1)).toBeEnabled();
  await expect(rows(page).nth(2)).toContainText('Lower A, your next session');
});

test('what the log shows is offered as a question, until it is asked', async ({ page }) => {
  const calls = await fakeCoach(page, undefined, { agent: (n) => [agentRoute('change'), agentText('Is it sore now?'), agentPass][n - 1] });
  await open(page);
  await makePlan(page);
  await expect(page.locator('ul.noticed')).toHaveCount(0);
  const saved = await stored(page);
  saved.logs = [workout(Date.now() - 60_000, [['bench-press', [[60, 8, 2]]]], 'Upper A')];
  saved.logs[0].exercises[0].note = 'Left shoulder pinched';
  await seed(page, saved);
  await saveCode(page);
  const notice = page.locator('ul.noticed button').first();
  await expect(notice).toContainText('Your note on Bench Press');
  await expect(notice).toContainText('“Left shoulder pinched”');
  await notice.click();
  const question = 'I noted "Left shoulder pinched" on Bench Press. Should I change anything?';
  await expect(page.locator('.bubble.user')).toHaveText(question);
  await expect(page.locator('.bubble.coach').last()).toHaveText('Is it sore now?');
  expect(calls.agent[0].body.messages.at(-1).content).toBe(question);
  await back(page).click();
  await expect(page.getByText('Your note on Bench Press')).toHaveCount(0);
});

test('asking switches to the chat; back, or the Coach tab, returns to the desk', async ({ page }) => {
  await fakeCoach(page, () => ({ body: sse('Keep going, ', 'you are on track.') }));
  await open(page);
  await makePlan(page);
  await saveCode(page);

  await ask(page, 'How is my week?');
  await expect(chatHeading(page)).toBeVisible();
  await expect(page.locator('.bubble.coach').last()).toHaveText('Keep going, you are on track.');
  // The typing box is at the end of the chat, in the page.
  await expect(page.getByLabel('Your question')).toBeVisible();

  await back(page).click();
  await expect(chatHeading(page)).toHaveCount(0);
  const last = page.locator('section.last');
  await expect(last).toContainText('How is my week?');
  await expect(last).toContainText('Keep going, you are on track.');

  await last.getByRole('button', { name: 'Open chat' }).click();
  await expect(chatHeading(page)).toBeVisible();
  // Tapping the open Coach tab goes back to the desk.
  await page.locator('nav.tabs').getByRole('button', { name: 'Coach' }).click();
  await expect(chatHeading(page)).toHaveCount(0);
  await expect(last).toBeVisible();

  // The tab always opens on the desk.
  await last.getByRole('button', { name: 'Open chat' }).click();
  await tab(page, 'Today');
  await tab(page, 'Coach');
  await expect(chatHeading(page)).toHaveCount(0);

  // A row sends at once and opens the chat.
  await rows(page).nth(0).click();
  await expect(chatHeading(page)).toBeVisible();
  await expect(page.locator('.bubble.user').last()).toHaveText('Give me my weekly check-in.');
});

test('the Tag shows the newest change: Review, then Applied with Undo, then nothing', async ({ page }) => {
  await fakeCoach(page, () => proposal('Two full-body sessions cover the week.', { change: 'week', days: 2 }));
  await open(page);
  await makePlan(page);
  await saveCode(page);
  await ask(page, 'Only two days left this week.');
  await expect(page.locator('section.card.proposal')).toBeVisible();
  await back(page).click();

  await expect(tag(page).locator('h2')).toHaveText('Change this week');
  await expect(tag(page).locator('.big')).toContainText('4 → 2');
  await expect(tag(page).locator('.big')).toContainText('sessions');
  await expect(tag(page)).toContainText('For the rest of this week: 2 sessions instead of 4.');
  await tag(page).getByRole('button', { name: 'Review change' }).click();
  await expect(sheet(page)).toBeVisible();
  await sheet(page).getByRole('button', { name: 'Apply' }).click();
  await expect(sheet(page)).toBeHidden();

  await expect(tag(page).locator('h2')).toHaveText('Applied');
  await expect(tag(page).locator('.big')).toContainText('4 → 2');
  await expect(tag(page)).toContainText('See it on Today.');
  await expect(tag(page).getByRole('button', { name: 'Open Today' })).toBeVisible();
  await tag(page).getByRole('button', { name: 'Undo' }).click();
  await expect(tag(page)).toHaveCount(0);
  expect((await stored(page)).week_plan).toBeUndefined();
});

test('an answer that arrives on another tab puts a dot on the Coach tab', async ({ page }) => {
  const waiting = [];
  // A chat reply skips the check step.
  const answers = [agentRoute('chat'), agentText('Thanks, good luck today.')];
  await fakeCoach(page, undefined, { agent: (n) => new Promise((go) => waiting.push(() => go(answers[n - 1]))) });
  await open(page);
  await saveCode(page);
  await ask(page, 'Thanks!');
  await tab(page, 'Today');
  for (const n of [1, 2]) {
    await expect.poll(() => waiting.length).toBeGreaterThanOrEqual(n);
    waiting[n - 1]();
  }
  const coachTab = page.locator('nav.tabs').getByRole('button', { name: /Coach/ });
  await expect(coachTab.locator('.dot')).toBeVisible();
  await expect(coachTab).toHaveAccessibleName('Coach new answer');
  await tab(page, 'Coach');
  await expect(coachTab.locator('.dot')).toHaveCount(0);
  await expect(page.locator('section.last')).toContainText('Thanks, good luck today.');
});

test.describe('accessibility (Chromium)', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'axe scan runs once, in Chromium');
  for (const scheme of ['light', 'dark']) {
    test(`the desk with a Tag passes axe in ${scheme} mode`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await fakeCoach(page, () => proposal('Two full-body sessions cover the week.', { change: 'week', days: 2 }));
      await open(page);
      await makePlan(page);
      await saveCode(page);
      await ask(page, 'Only two days left this week.');
      await expect(page.locator('section.card.proposal')).toBeVisible();
      await back(page).click();
      await expect(tag(page)).toBeVisible();
      const scan = async () => (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze()).violations.map((v) => v.id);
      expect(await scan(), 'desk').toEqual([]);
      await page.locator('section.last').getByRole('button', { name: 'Open chat' }).click();
      expect(await scan(), 'chat').toEqual([]);
    });
  }
});
