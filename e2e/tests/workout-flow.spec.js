import { test, expect, open, tab, resume, makePlan, startSession, logSet, stored, stubDemos } from './helpers.js';

const exercises = async (page) => (await stored(page)).active.exercises;
const card = (page, i = 0) => page.locator('main section.ex-card').nth(i);

test('the workout fills the screen, waits behind a bar when minimised, and reopens after a reload', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  await expect(page.locator('nav.tabs')).toHaveCount(0);
  await page.getByRole('button', { name: 'Minimise workout' }).click();
  await expect(page.locator('nav.tabs button')).toHaveCount(4);
  await expect(page.locator('.wk-mini')).toContainText('Workout in progress');
  await expect(page.locator('section.next')).toContainText('Workout in progress');
  await resume(page);
  await page.reload();
  await expect(page.locator('main.workout h2.page')).toHaveText('Upper A');
  await expect(page.locator('nav.tabs')).toHaveCount(0);
});

test('a rough readiness check takes a set off each exercise and says why', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await tab(page, 'Today');
  await page.getByRole('button', { name: 'Start workout' }).click();
  const check = page.getByRole('dialog', { name: 'How do you feel?' });
  const answer = (question, word) => check.getByRole('group', { name: question }).getByRole('button', { name: word }).click();
  await answer('Sleep', 'Poor');
  await answer('Soreness', 'Very sore');
  // The advice waits for all three answers.
  await expect(check.locator('.advice')).toBeEmpty();
  await answer('Energy', 'Okay');
  await expect(check.locator('.advice')).toContainText('Rough day: one set fewer on each exercise, same weights.');
  await check.getByRole('button', { name: 'Start workout' }).click();
  await expect(page.locator('main.workout .advice')).toContainText('Rough day');
  const saved = await stored(page);
  expect(saved.active.readiness).toEqual({ sleep: 'poor', energy: 'okay', soreness: 'poor' });
  const planned = saved.plan.sessions[0].exercises;
  saved.active.exercises.forEach((e, i) => {
    const want = planned[i].sets > 2 ? planned[i].sets - 1 : planned[i].sets;
    expect(e.sets).toHaveLength(want);
  });
});

test('starting without answers keeps the plan as it is', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  const saved = await stored(page);
  expect(saved.active.readiness).toBeUndefined();
  expect(saved.active.exercises.map((e) => e.sets.length)).toEqual(saved.plan.sessions[0].exercises.map((e) => e.sets));
  await expect(page.locator('main.workout .advice')).toHaveCount(0);
});

test('a warm-up set gets a W, keeps the numbering for working sets, and adds no volume', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  await page.getByRole('button', { name: /^Set 1,/ }).first().click();
  const sheet = page.getByRole('dialog', { name: 'Set type' });
  await expect(sheet.getByRole('button', { name: /^Working set/ })).toHaveAttribute('aria-pressed', 'true');
  await sheet.getByRole('button', { name: /^Warm-up/ }).click();
  await expect(sheet).toBeHidden();
  await expect(card(page).locator('.set .n')).toHaveText(['W', '1', '2']);
  // Warm-ups are counted apart from the sets after them.
  await expect(page.locator('section.wk-tag .tag-sub')).toHaveText('Warm-up 1 of 1');
  await logSet(page, 0, { kg: 40, reps: 10 });
  await logSet(page, 1, { kg: 60, reps: 8 });
  expect((await exercises(page))[0].sets.map((s) => s.kind ?? 'normal')).toEqual(['warmup', 'normal', 'normal']);
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await expect(page.locator('section.summary .tag-num')).toHaveText('480 kg');
});

test('a set can be swiped away, or deleted from its menu', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8 });
  // Start on the Previous cell, so the drag doesn't begin in a text field.
  const box = await card(page).locator('.set-wrap .set .prev').nth(1).boundingBox();
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - 50, y, { steps: 3 });
  await page.mouse.move(x - 110, y, { steps: 4 });
  await page.mouse.up();
  const del = card(page).locator('.set-del').nth(1);
  await expect(del).toHaveAttribute('aria-hidden', 'false');
  await del.click();
  await expect(card(page).locator('.set-wrap')).toHaveCount(2);
  expect((await exercises(page))[0].sets).toHaveLength(2);
  // The ticked first set survived.
  await expect(card(page).locator('.set.done')).toHaveCount(1);

  await page.getByRole('button', { name: /^Set 2,/ }).first().click();
  await page.getByRole('dialog', { name: 'Set type' }).getByRole('button', { name: 'Delete set' }).click();
  await expect(card(page).locator('.set-wrap')).toHaveCount(1);
});

test('a scroll that starts vertical does not slide the row', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  const row = card(page).locator('.set-wrap .set').first();
  const box = await row.boundingBox();
  await page.mouse.move(box.x + 10, box.y + 10);
  await page.mouse.down();
  await page.mouse.move(box.x + 5, box.y + 60, { steps: 5 });
  await page.mouse.move(box.x - 80, box.y + 62, { steps: 5 });
  await page.mouse.up();
  await expect(card(page).locator('.set-del').first()).toHaveAttribute('aria-hidden', 'true');
});

test('swapping just for today leaves the plan; swapping for good changes it', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  await page.getByRole('button', { name: 'Options for Bench Press' }).click();
  const sheet = page.getByRole('dialog', { name: 'Exercise options' });
  await expect(sheet.getByRole('button', { name: 'Just today' })).toHaveAttribute('aria-pressed', 'true');
  await sheet.getByRole('button', { name: /^Dumbbell Bench Press/ }).click();
  await expect(card(page).locator('h3')).toHaveText('Dumbbell Bench Press');
  expect((await exercises(page))[0].planned.exercise_id).toBe('db-bench-press');
  expect((await stored(page)).plan.sessions[0].exercises[0].exercise_id).toBe('bench-press');

  // Changing mind: for good, the plan's Bench Press is what gets replaced.
  await page.getByRole('button', { name: 'Options for Dumbbell Bench Press' }).click();
  await sheet.getByRole('button', { name: 'Every time' }).click();
  await sheet.getByRole('button', { name: /^Machine Chest Press/ }).click();
  await expect(card(page).locator('h3')).toHaveText('Machine Chest Press');
  expect((await stored(page)).plan.sessions[0].exercises[0].exercise_id).toBe('machine-chest-press');
});

test('notes, moving and removing an exercise', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  const names = async () => card(page).locator('h3').allTextContents();
  const first = (await page.locator('main section.ex-card h3').allTextContents()).slice(0, 2);
  const sheet = page.getByRole('dialog', { name: 'Exercise options' });

  await page.getByRole('button', { name: `Options for ${first[0]}` }).click();
  await sheet.getByLabel('Note').fill('Seat on 4, wide grip');
  await sheet.getByRole('button', { name: 'Save note' }).click();
  await expect(card(page).locator('.ex-note')).toHaveText('Seat on 4, wide grip');
  expect((await exercises(page))[0].note).toBe('Seat on 4, wide grip');

  await page.getByRole('button', { name: `Options for ${first[0]}` }).click();
  await expect(sheet.getByRole('button', { name: 'Move up' })).toBeDisabled();
  await sheet.getByRole('button', { name: 'Move down' }).click();
  await expect(page.locator('main section.ex-card h3').nth(0)).toHaveText(first[1]);
  await expect(page.locator('main section.ex-card h3').nth(1)).toHaveText(first[0]);
  // The note moved with its exercise, which stays the open one.
  await expect(card(page, 1)).toHaveClass(/current/);
  await expect(card(page, 1).locator('.ex-note')).toHaveText('Seat on 4, wide grip');

  const count = await page.locator('main section.ex-card').count();
  await card(page, 0).locator('button.ex-line').click();
  await expect(card(page, 0)).toHaveClass(/current/);
  await page.getByRole('button', { name: `Options for ${first[1]}` }).click();
  await sheet.getByRole('button', { name: 'Remove from this workout' }).click();
  await expect(page.locator('main section.ex-card')).toHaveCount(count);
  await sheet.getByRole('button', { name: 'Tap again to remove' }).click();
  await expect(page.locator('main section.ex-card')).toHaveCount(count - 1);
  expect(await names()).toEqual([first[0]]);
});

test('a first-time lift shows every form cue; How to do it and its name open its sheet', async ({ page }) => {
  await stubDemos(page);
  await open(page);
  await makePlan(page);
  await startSession(page, 'Upper A');
  await expect(card(page).locator('.cue-list li')).toHaveCount(3);
  await page.getByRole('button', { name: 'How to do it' }).click();
  const how = page.getByRole('dialog', { name: 'Bench Press' });
  await expect(how.locator('ol.how-steps li')).toHaveCount(3);
  await expect(how.locator('ol.how-steps li').first()).toContainText('shoulder blades');
  await expect(how.locator('.how-facts')).toContainText('Chest');
  // The workout screen already shows the dose and target.
  await expect(how.locator('section.ex-plan')).toHaveCount(0);
  // The chosen demo plays inside the app, and stops when the sheet closes.
  const video = how.locator('iframe[title="Bench Press demo"]');
  await expect(video).toHaveAttribute('src', 'https://www.youtube-nocookie.com/embed/gMgvBspQ9lk?playsinline=1&rel=0');
  await how.getByRole('button', { name: 'Close' }).click();
  await expect(video).toHaveCount(0);
  // The exercise's name opens the same sheet.
  await card(page).getByRole('button', { name: 'Bench Press', exact: true }).click();
  await expect(how.locator('ol.how-steps li')).toHaveCount(3);
});

test('the screen stays awake during a workout and may sleep after it', async ({ page }) => {
  await page.addInitScript(() => {
    window.__lock = [];
    Object.defineProperty(navigator, 'wakeLock', {
      configurable: true,
      value: {
        request: async (type) => {
          window.__lock.push(`request ${type}`);
          return { release: async () => window.__lock.push('release'), addEventListener() {} };
        },
      },
    });
  });
  await open(page);
  await makePlan(page);
  expect(await page.evaluate(() => window.__lock)).toEqual([]);
  await startSession(page, 'Upper A');
  await expect.poll(() => page.evaluate(() => window.__lock)).toEqual(['request screen']);
  await logSet(page, 0, { kg: 60, reps: 8 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await expect.poll(() => page.evaluate(() => window.__lock)).toEqual(['request screen', 'release']);
});

test('the finish Tag prints the kg lifted when there is no record', async ({ page }) => {
  await open(page);
  await makePlan(page);
  for (const [i, name] of ['Upper A', 'Lower A'].entries()) {
    await startSession(page, name);
    await logSet(page, 0, { kg: 60, reps: 8 });
    await page.getByRole('button', { name: 'Finish workout' }).click();
    const summary = page.locator('section.summary');
    await expect(summary.locator('.tag h2')).toHaveText('Workout complete');
    await expect(summary.locator('.tag-num')).toHaveText('480 kg');
    await expect(summary.locator('.tag-sub')).toHaveText(`${name} · your ${i === 0 ? '1st' : '2nd'} workout`);
    await page.getByRole('button', { name: 'Done' }).click();
  }
});
