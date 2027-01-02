import AxeBuilder from '@axe-core/playwright';
import { test, expect, open, tab, settings, makePlan, startSession, logSet, stored } from './helpers.js';
import { CODE, sse, fakeCoach, saveCode, ask, agentRoute, agentText, agentTool, agentPass, openChat } from './fake-server.js';

// The coach as an agent: the app sends each step of a turn to /agent and runs
// the tools itself. Routed requests skip the service worker (see coach.spec.js).
test.use({ serviceWorkers: 'block' });

const KNEE = 'Left knee sore on deep squats';
const TWO_DAYS = 'I can only train twice this week.';
const GOOD = 'Two full-body sessions still cover every muscle this week. Tap Review to see it, and Apply if it suits you.';

const progress = (page) => page.locator('.bubble.thinking');
// Coach replies, not the progress label, which is a coach bubble too.
const replies = (page) => page.locator('.bubble.coach:not(.thinking)');
const card = (page) => page.locator('section.card.proposal').last();
const sheet = (page) => page.locator('dialog.sheet.review');
const applyChange = async (page) => {
  await card(page).getByRole('button', { name: 'Review' }).click();
  await sheet(page).getByRole('button', { name: 'Apply' }).click();
  await expect(sheet(page)).toBeHidden();
};
const steps = (calls) => calls.agent.map((c) => c.body.step);
const script = (...answers) => (n) => answers[n - 1];

/** Answers /agent calls in order, each only once the test lets it go. */
function held(answers) {
  const waiting = [];
  return { waiting, agent: (n) => new Promise((go) => waiting.push(() => go(answers[n - 1]))) };
}

/** Lets the nth held call go once it has arrived. */
async function release(held, n) {
  await expect.poll(() => held.waiting.length).toBeGreaterThanOrEqual(n);
  held.waiting[n - 1]();
}

const CHANGE = [
  agentRoute('change'),
  agentTool('week_status', {}),
  agentTool('propose_change', { change: 'week', days: 2 }),
  agentText(GOOD),
  agentPass,
];

test('a change: each step shows what the coach is doing, then the card, and Apply marks it applied', async ({ page }) => {
  const turn = held(CHANGE);
  const calls = await fakeCoach(page, undefined, { agent: turn.agent });
  await open(page);
  await makePlan(page);
  await saveCode(page);
  await ask(page, TWO_DAYS);
  const labels = ['Reading your message…', 'Writing…', 'Looking at your week…', 'Trying the change…', 'Double-checking…'];
  for (const [i, label] of labels.entries()) {
    await expect(progress(page)).toHaveText(label);
    await expect(page.getByRole('button', { name: 'Send' })).toBeDisabled();
    await release(turn, i + 1);
  }
  await expect(progress(page)).toHaveCount(0);
  await expect(replies(page)).toHaveText(GOOD);
  await expect(card(page).locator('h3')).toHaveText('Change this week');
  await expect(card(page)).toContainText('For the rest of this week: 2 sessions instead of 4.');

  expect(steps(calls)).toEqual(['route', 'act', 'act', 'act', 'check']);
  for (const c of calls.agent) expect(c.headers['x-coach-code']).toBe(CODE);
  expect(calls.agent[0].body.messages).toEqual([{ role: 'user', content: TWO_DAYS }]);
  expect(calls.agent[1].body.intent).toBe('change');
  // Only /agent: no /coach, and the notes come from the turn, not /memory.
  expect(calls).toHaveLength(0);
  expect(calls.memory).toHaveLength(0);

  await applyChange(page);
  await expect(card(page).locator('.applied')).toHaveText('Applied. See Today.');
  const saved = await stored(page);
  expect(saved.week_plan.sessions.map((s) => s.name)).toEqual(['Full Body A', 'Full Body B']);
  expect(saved.coach.applied).toHaveLength(1);
  // Saved as the older path saves a change, so the card, backups and merging work as before.
  expect(saved.coach.chat.map((m) => m.text)).toEqual([TWO_DAYS, `${GOOD}\n<change>{"change":"week","days":2}</change>`]);
});

test('a question is routed, answered and carried into the next one', async ({ page }) => {
  const calls = await fakeCoach(page, undefined, {
    agent: script(
      agentRoute('ask'),
      agentText('Three sets hit your range.\n- Keep 1 to 3 in reserve\n- Add a rep next time'),
      agentPass,
      agentRoute('ask'),
      agentText('Squats work the same way.'),
      agentPass,
    ),
  });
  await open(page);
  await makePlan(page);
  await saveCode(page);
  await ask(page, 'Why 3 sets of bench?');
  const answer = replies(page).last();
  await expect(answer.locator('p')).toHaveText('Three sets hit your range.');
  await expect(answer.locator('li')).toHaveText(['Keep 1 to 3 in reserve', 'Add a rep next time']);
  await expect(page.locator('.bubble.user')).toHaveText('Why 3 sets of bench?');
  await expect(page.getByLabel('Your question')).toHaveValue('');
  expect(steps(calls)).toEqual(['route', 'act', 'check']);
  expect(calls.agent[1].body.intent).toBe('ask');
  expect(calls.agent[1].body.context).toContain('Upper A (next up):');

  await ask(page, 'And for squats?');
  await expect(replies(page)).toHaveCount(2);
  expect(calls.agent[3].body.messages.map((m) => m.role)).toEqual(['user', 'assistant', 'user']);
  await expect.poll(async () => (await stored(page)).coach.chat.map((m) => m.from)).toEqual(['athlete', 'coach', 'athlete', 'coach']);
});

test('review and check-in go straight to their specialist', async ({ page }) => {
  const calls = await fakeCoach(page, undefined, { agent: (_, body) => (body.step === 'act' ? agentText('Good work.') : agentPass) });
  await open(page);
  await makePlan(page);
  await saveCode(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8, rir: 2 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await page.getByRole('button', { name: 'Ask the coach for a review' }).click();
  await expect(page.locator('nav.tabs button.active')).toHaveText('Coach');
  await expect(replies(page)).toHaveText('Good work.');
  expect(calls.agent.map((c) => c.body.step)).toEqual(['act', 'check']);
  expect(calls.agent[0].body.intent).toBe('review');

  await tab(page, 'Progress');
  await page.getByRole('button', { name: 'Weekly check-in with the coach' }).click();
  await expect(replies(page)).toHaveCount(2);
  expect(calls.agent[2].body).toMatchObject({ step: 'act', intent: 'checkin' });
});

test('a note the coach saves shows in Settings and goes into the next turn', async ({ page }) => {
  const calls = await fakeCoach(page, undefined, {
    agent: script(
      agentRoute('ask'),
      agentTool('add_note', { text: KNEE }),
      agentText('Noted. Box squats to parallel are a good fit for now.'),
      agentPass,
      agentRoute('ask'),
      agentText('Fine.'),
      agentPass,
    ),
  });
  await open(page);
  await makePlan(page);
  await saveCode(page);
  await ask(page, 'My left knee is sore on deep squats.');
  await expect(replies(page)).toHaveText('Noted. Box squats to parallel are a good fit for now.');
  await settings(page);
  await expect(page.locator('ul.notes li')).toHaveCount(1);
  await expect(page.locator('ul.notes')).toContainText(KNEE);
  expect(calls.memory).toHaveLength(0);

  await tab(page, 'Coach');
  await ask(page, 'What about leg day?');
  await expect(replies(page)).toHaveCount(2);
  expect(calls.agent[5].body.context).toContain(KNEE);
});

test('one Send makes exactly one turn, even after the reply and later updates', async ({ page }) => {
  // As in docs/scripts/coach3.mjs, where one Send showed the question 3 times.
  const calls = await fakeCoach(page, undefined, {
    agent: script(CHANGE[0], CHANGE[2], CHANGE[3], CHANGE[4], agentRoute('chat'), agentText('Any time.')),
  });
  await open(page);
  await makePlan(page);
  await page.reload();
  await saveCode(page);
  await ask(page, TWO_DAYS);
  await expect(card(page).locator('h3')).toHaveText('Change this week');
  await applyChange(page);
  await expect(card(page).locator('.applied')).toBeVisible();
  await tab(page, 'Today');
  await tab(page, 'Coach');
  // A second question marks the end: anything sent again would come before it.
  await ask(page, 'Thanks.');
  await expect(replies(page)).toHaveCount(2);
  expect(steps(calls)).toEqual(['route', 'act', 'act', 'check', 'route', 'act']);
  await expect(page.locator('.bubble.user')).toHaveText([TWO_DAYS, 'Thanks.']);
  await expect.poll(async () => (await stored(page)).coach.chat.map((m) => m.from)).toEqual(['athlete', 'coach', 'athlete', 'coach']);
});

test.describe('a Worker without /agent', () => {
  // The browser logs the 404 from /agent.
  test.use({ allowedErrors: [/status of 404/] });

  test('the app falls back to /coach and /memory', async ({ page }) => {
    const calls = await fakeCoach(page, () => ({ body: sse('Good ', 'work.') }), { notes: () => [KNEE] });
    await open(page);
    await saveCode(page);
    await ask(page, 'My left knee is sore on deep squats.');
    await expect(replies(page)).toHaveText('Good work.');
    expect(steps(calls)).toEqual(['route']);
    expect(calls).toHaveLength(1);
    expect(calls[0].body.messages).toEqual([{ role: 'user', content: 'My left knee is sore on deep squats.' }]);
    await expect.poll(() => calls.memory.length).toBe(1);
    await settings(page);
    await expect(page.locator('ul.notes')).toContainText(KNEE);
  });
});

test.describe('failures', () => {
  // The browser logs failed requests; those are expected here.
  test.use({ allowedErrors: [/Failed to load resource|Fetch API cannot load/] });

  test('each failure explains itself, a failed turn saves nothing, and the coach keeps working', async ({ page }) => {
    const calls = await fakeCoach(page, undefined, {
      agent: script(
        { status: 401 },
        { status: 429 },
        // A dropped connection and a server error are tried once more.
        { abort: true },
        { abort: true },
        // A note is made, then the next call fails: the note must not be kept.
        agentRoute('ask'),
        agentTool('add_note', { text: KNEE }),
        { status: 502 },
        { status: 502 },
        agentRoute('ask'),
        agentText('Fine.'),
        agentPass,
      ),
    });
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
    await expect(lastError()).toContainText("The coach couldn't answer just now (error 502). Try again.");
    await expect(progress(page)).toHaveCount(0);
    expect((await stored(page)).coach.notes).toEqual([]);

    await ask(page, 'five');
    await expect(replies(page)).toHaveText(['Fine.']);
    await expect(page.locator('.bubble.error')).toHaveCount(4);
    expect(steps(calls)).toHaveLength(11);
    expect(calls.memory).toHaveLength(0);
    await settings(page);
    await expect(page.getByText('No notes yet.', { exact: false })).toBeVisible();
  });

  test('a call that takes over 25 s ends the turn', async ({ page }) => {
    // The page clock is faked, so 25 s pass at once.
    await page.clock.install();
    const calls = await fakeCoach(page, undefined, {
      agent: script(agentRoute('ask'), { hang: true }, agentRoute('ask'), agentText('Fine.'), agentPass),
    });
    await open(page);
    await saveCode(page);
    await ask(page, 'one');
    await expect(progress(page)).toHaveText('Writing…');
    await expect.poll(() => calls.agent.length).toBe(2);
    await page.clock.fastForward(25_000);
    await expect(page.locator('.bubble.error')).toContainText('The coach took too long. Try again.');
    await expect(progress(page)).toHaveCount(0);
    await ask(page, 'two');
    await expect(replies(page)).toHaveText('Fine.');
  });
});

test.describe('getting an answer after all', () => {
  // A sync cut off by the reload logs an error in WebKit.
  test.use({ allowedErrors: [/Failed to load resource|Fetch API cannot load|access control checks/] });
  const tryAgain = (page) => page.getByRole('button', { name: 'Try again' });

  test('one server hiccup in a turn goes unnoticed', async ({ page }) => {
    const calls = await fakeCoach(page, undefined, {
      agent: script(agentRoute('ask'), { status: 502 }, agentText('Rest 2 minutes.'), agentPass),
    });
    await open(page);
    await saveCode(page);
    await ask(page, 'How long do I rest?');
    await expect(replies(page)).toHaveText('Rest 2 minutes.');
    await expect(page.locator('.bubble.error')).toHaveCount(0);
    expect(steps(calls)).toEqual(['route', 'act', 'act', 'check']);
    expect(calls.agent[2].body).toEqual(calls.agent[1].body);
  });

  test('Try again asks the same question once more, also after a reload', async ({ page }) => {
    const calls = await fakeCoach(page, undefined, {
      agent: script({ status: 429 }, { status: 429 }, agentRoute('ask'), agentText('Rest 2 minutes.'), agentPass),
    });
    await open(page);
    await saveCode(page);
    await ask(page, 'How long do I rest?');
    await expect(page.locator('.bubble.error')).toHaveCount(1);
    await tryAgain(page).click();
    await expect.poll(() => calls.agent.length).toBe(2);
    await expect(page.locator('.bubble.error')).toHaveCount(1);

    await page.reload();
    await tab(page, 'Coach');
    await openChat(page);
    await expect(page.locator('.unanswered')).toContainText('No answer yet.');
    await tryAgain(page).click();
    await expect(replies(page)).toHaveText('Rest 2 minutes.');
    await expect(tryAgain(page)).toHaveCount(0);
    // Asked once, and the coach doesn't see it twice.
    expect(calls.agent[2].body.messages).toEqual([{ role: 'user', content: 'How long do I rest?' }]);
    expect((await stored(page)).coach.chat.map((m) => m.text)).toEqual(['How long do I rest?', 'Rest 2 minutes.']);
  });

  test('Stop ends the turn at once, and a late answer changes nothing', async ({ page }) => {
    const turn = held([agentRoute('chat'), agentText('Too late.')]);
    const calls = await fakeCoach(page, undefined, { agent: turn.agent });
    await open(page);
    await saveCode(page);
    await ask(page, 'Thanks!');
    await release(turn, 1);
    await expect.poll(() => turn.waiting.length).toBe(2);
    await page.getByRole('button', { name: 'Stop' }).click();
    await expect(progress(page)).toHaveCount(0);
    await expect(page.locator('.unanswered')).toContainText('No answer yet.');
    await page.getByLabel('Your question').fill('Next one');
    await expect(page.getByRole('button', { name: 'Send' })).toBeEnabled();
    await release(turn, 2);
    await page.waitForTimeout(300);
    await expect(replies(page)).toHaveCount(0);
    expect(calls.agent).toHaveLength(2);
    expect((await stored(page)).coach.chat.map((m) => m.text)).toEqual(['Thanks!']);
  });

  test('chest pain gets the safety advice even without a connection', async ({ page }) => {
    await fakeCoach(page, undefined, { agent: () => ({ abort: true }) });
    await open(page);
    await saveCode(page);
    await ask(page, 'I got chest pain on bench.');
    await expect(page.locator('.bubble.error')).toContainText('Please stop training and get checked by a doctor');
  });
});

test('a waiting change comes along when the coach says to tap Apply', async ({ page }) => {
  await fakeCoach(page, undefined, {
    agent: script(...CHANGE, agentRoute('change'), agentText('Only you can: tap Apply on the change.'), agentPass),
  });
  await open(page);
  await makePlan(page);
  await saveCode(page);
  await ask(page, TWO_DAYS);
  await expect(card(page)).toBeVisible();
  await ask(page, 'Apply it for me.');
  await expect(replies(page).last()).toHaveText('Only you can: tap Apply on the change.');
  await expect(page.locator('section.card.proposal')).toHaveCount(2);
  await applyChange(page);
  await expect(card(page).locator('.applied')).toHaveText('Applied. See Today.');
});

test('the chat shows what the coach remembered, and it can be forgotten there', async ({ page }) => {
  await fakeCoach(page, undefined, {
    agent: script(agentRoute('ask'), agentTool('add_note', { text: KNEE }), agentText('Noted. Take care of it.'), agentPass),
  });
  await open(page);
  await saveCode(page);
  await ask(page, 'My left knee is sore on deep squats.');
  const noted = page.locator('.remembered');
  await expect(noted).toContainText(`Remembered: ${KNEE}`);
  await noted.getByRole('button', { name: `Forget: ${KNEE}` }).click();
  await expect(noted).toHaveCount(0);
  await settings(page);
  await expect(page.getByText('No notes yet.', { exact: false })).toBeVisible();
});

test('the label pulses, and stays still with reduced motion', async ({ page }) => {
  const dot = () => progress(page).evaluate((el) => getComputedStyle(el, '::before').animationName);
  const turn = held([agentRoute('ask'), agentText('Fine.'), agentPass, agentRoute('ask'), agentText('Fine.'), agentPass]);
  await fakeCoach(page, undefined, { agent: turn.agent });
  await open(page);
  await saveCode(page);
  await ask(page, 'one');
  await expect(progress(page)).toHaveText('Reading your message…');
  expect(await dot()).not.toBe('none');
  for (const n of [1, 2, 3]) await release(turn, n);
  await expect(replies(page)).toHaveCount(1);

  await page.emulateMedia({ reducedMotion: 'reduce' });
  await ask(page, 'two');
  await expect(progress(page)).toHaveText('Reading your message…');
  expect(await dot()).toBe('none');
  for (const n of [4, 5, 6]) await release(turn, n);
  await expect(replies(page)).toHaveCount(2);
});

test('at 320 px a long label, the reply and the card fit without sideways scrolling', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  const overflow = () => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  const turn = held([
    agentRoute('change'),
    agentTool('exercise_history', { exercise: 'Romanian Deadlift' }),
    agentTool('propose_change', { change: 'week', days: 2 }),
    agentText(GOOD),
    agentPass,
  ]);
  await fakeCoach(page, undefined, { agent: turn.agent });
  await open(page);
  await makePlan(page);
  await saveCode(page);
  await ask(page, TWO_DAYS);
  for (const n of [1, 2]) await release(turn, n);
  await expect(progress(page)).toHaveText('Checking your Romanian Deadlift history…');
  expect(await overflow(), 'progress').toBeLessThanOrEqual(0);
  for (const n of [3, 4, 5]) await release(turn, n);
  await expect(card(page).locator('h3')).toHaveText('Change this week');
  expect(await overflow(), 'reply and card').toBeLessThanOrEqual(0);
  await card(page).getByRole('button', { name: 'Review' }).click();
  await sheet(page).getByText('Sessions after the change').click();
  const panel = sheet(page).locator('.sheet-panel');
  expect(await panel.evaluate((el) => el.scrollWidth - el.clientWidth), 'review sheet').toBeLessThanOrEqual(0);
  // Apply stays on screen without scrolling the sheet.
  await expect(sheet(page).getByRole('button', { name: 'Apply' })).toBeInViewport();
});

test.describe('accessibility (Chromium)', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'axe scan runs once, in Chromium');

  for (const scheme of ['light', 'dark']) {
    test(`the progress label and a proposed change pass axe in ${scheme} mode`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      const turn = held(CHANGE);
      await fakeCoach(page, undefined, { agent: turn.agent });
      await open(page);
      await makePlan(page);
      await saveCode(page);
      const scan = async () =>
        (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze()).violations.map(
          (v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).slice(0, 3).join(' | ')}`,
        );
      await ask(page, TWO_DAYS);
      await expect(progress(page)).toHaveText('Reading your message…');
      expect(await scan(), 'progress').toEqual([]);
      for (const n of [1, 2, 3, 4, 5]) await release(turn, n);
      await expect(card(page).locator('h3')).toBeVisible();
      expect(await scan(), 'reply and change').toEqual([]);
    });
  }
});
