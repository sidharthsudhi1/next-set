import { test, expect, open, tab, makePlan, stored, seed, startSession, logSet, stubDemos, workingRows, doRampSets } from './helpers.js';

const firstSets = async (page) => (await stored(page)).active.exercises[0].sets;

test.beforeEach(async ({ page }) => {
  await open(page);
  await makePlan(page);
});

test('logs a session and moves to the next one', async ({ page }) => {
  await startSession(page, 'Upper A');
  await expect(page.locator('main section.ex-card h3').first()).toHaveText('Bench Press');
  for (let i = 0; i < 3; i++) await logSet(page, i, { kg: 60, reps: 10 - i, rir: 2 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  const saved = await stored(page);
  expect(saved.active).toBeNull();
  expect(saved.logs).toHaveLength(1);
  expect(saved.logs[0].exercises).toHaveLength(1);
  expect(saved.logs[0].exercises[0].sets.map((s) => s.reps)).toEqual([10, 9, 8]);
  expect(saved.next_session).toBe(1);
  // The summary stands alone; the next session shows after Done.
  await expect(page.locator('section.next')).toHaveCount(0);
  await page.getByRole('button', { name: 'Done' }).click();
  await expect(page.locator('section.next h2')).toContainText('Lower A');
});

test('session lengths show the warm-up apart from the lifting', async ({ page }) => {
  // Upper days warm up with 5 min of cardio and three 1-min moves.
  const length = /^\d+ min \+ 8 min warm-up$/;
  await tab(page, 'Today');
  await expect(page.locator('section.next .chip').first()).toHaveText(length);
  await expect(page.locator('section.session-row .muted').first()).toHaveText(/^\d+ min \+ \d+ min warm-up · \d+ exercises · \d+ sets$/);
  await tab(page, 'Program');
  await expect(page.locator('.sess-head .chip').first()).toHaveText(/^about \d+ min \+ 8 min warm-up$/);
});

test('inputs take comma decimals and ignore junk', async ({ page }) => {
  await startSession(page, 'Upper A');
  const kg = page.getByLabel('Weight in kg').first();
  const reps = page.getByLabel('Reps', { exact: true }).first();
  const rir = page.getByLabel('Reps in reserve').first();
  const cases = [
    [kg, '62,5', (s) => s.weight_kg, 62.5],
    [kg, 'abc', (s) => s.weight_kg, 0],
    [kg, '-5', (s) => s.weight_kg, 0],
    [kg, '1e40', (s) => s.weight_kg, 0],
    [reps, '150', (s) => s.reps, 99],
    [reps, '8.9', (s) => s.reps, 8],
    [rir, '15', (s) => s.rir, 10],
    [rir, '', (s) => s.rir, null],
  ];
  for (const [input, text, field, want] of cases) {
    await input.fill(text);
    await expect.poll(async () => field((await firstSets(page))[0]), { message: text }).toBe(want);
  }
});

test('typing never loses focus or characters', async ({ page }) => {
  await startSession(page, 'Upper A');
  const kg = page.getByLabel('Weight in kg').first();
  await kg.click();
  await kg.pressSequentially('102.5', { delay: 30 });
  await expect(kg).toHaveValue('102.5');
  await expect(kg).toBeFocused();
  await expect.poll(async () => (await firstSets(page))[0].weight_kg).toBe(102.5);
});

test('tapping a pre-filled field selects it, so typing replaces the value', async ({ page }, info) => {
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 80, reps: 8 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await page.getByRole('button', { name: 'Done' }).click();
  await startSession(page, 'Upper A');
  // Set 1, after the ramp's warm-ups.
  const kg = workingRows(page).first().getByLabel('Weight in kg');
  const reps = workingRows(page).first().getByLabel('Reps', { exact: true });
  await expect(kg).toHaveValue('80');
  await expect(reps).toHaveValue('9');
  await kg.tap();
  await page.keyboard.type('85');
  await expect(kg).toHaveValue('85');
  await reps.tap();
  await page.keyboard.type('7');
  await expect(reps).toHaveValue('7');
  await expect.poll(async () => (await firstSets(page)).find((s) => !s.kind)).toMatchObject({ weight_kg: 85, reps: 7 });
  // On iPhone a second tap in the same field places the caret, to fix one
  // digit. Android keeps a selection that is tapped, in any page.
  if (info.project.name === 'iphone-webkit') {
    await reps.tap();
    expect(await reps.evaluate((el) => el.selectionStart === el.selectionEnd)).toBe(true);
  }
  // Moving between fields without a tap (the keyboard's next arrow) selects too.
  await page.getByLabel('Weight in kg').nth(1).focus();
  await page.keyboard.type('90');
  await expect(page.getByLabel('Weight in kg').nth(1)).toHaveValue('90');
});

test('reps start at the target, and a set with the reps cleared cannot be ticked', async ({ page }) => {
  await startSession(page, 'Upper A');
  // First time on the lift: the bottom of the 6–10 range.
  await expect(page.getByLabel('Reps', { exact: true }).first()).toHaveValue('6');
  await page.getByLabel('Reps', { exact: true }).first().fill('');
  await page.getByRole('button', { name: 'Mark set done' }).first().click();
  await expect(page.getByLabel('Reps', { exact: true }).first()).toBeFocused();
  await expect(page.locator('.set.done')).toHaveCount(0);
  await expect(page.locator('section.wk-tag h2')).toHaveText('Bench Press');
  expect((await firstSets(page))[0].done).toBe(false);
});

test('a ticked set can be unticked', async ({ page }) => {
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 50, reps: 8 });
  await expect(page.locator('.set.done')).toHaveCount(1);
  await page.getByRole('button', { name: 'Mark set done' }).first().click();
  await expect(page.locator('.set.done')).toHaveCount(0);
  expect((await firstSets(page))[0].done).toBe(false);
});

test('adding a set copies the weight and keeps earlier entries', async ({ page }) => {
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 70, reps: 6, rir: 1 });
  await page.getByLabel('Weight in kg').nth(2).fill('65');
  await page.getByRole('button', { name: '+ Add set' }).first().click();
  const kgInputs = page.locator('main section.ex-card').first().getByLabel('Weight in kg');
  await expect(kgInputs).toHaveCount(4);
  await expect(kgInputs.nth(3)).toHaveValue('65');
  await expect(kgInputs.nth(0)).toHaveValue('70');
  await expect(page.locator('main section.ex-card').first().locator('.set.done')).toHaveCount(1);
  expect(await firstSets(page)).toHaveLength(4);
});

test('a reload mid-workout restores every entry', async ({ page }) => {
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 62.5, reps: 10, rir: 2 });
  await page.getByLabel('Weight in kg').nth(1).fill('60');
  await page.reload();
  await expect(page.locator('h2.page')).toHaveText('Upper A');
  await expect(page.getByLabel('Weight in kg').nth(0)).toHaveValue('62.5');
  await expect(page.getByLabel('Reps', { exact: true }).nth(0)).toHaveValue('10');
  await expect(page.getByLabel('Reps in reserve').nth(0)).toHaveValue('2');
  await expect(page.getByLabel('Weight in kg').nth(1)).toHaveValue('60');
  await expect(page.locator('.set.done')).toHaveCount(1);
});

test('finishing with nothing done saves nothing and keeps the rotation', async ({ page }) => {
  await startSession(page, 'Upper A');
  await page.getByRole('button', { name: 'Finish workout' }).click();
  const saved = await stored(page);
  expect(saved.logs).toHaveLength(0);
  expect(saved.next_session).toBe(0);
  await expect(page.locator('section.next h2')).toContainText('Upper A');
});

test('discarding needs a second tap', async ({ page }) => {
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8 });
  await page.getByRole('button', { name: 'Discard' }).click();
  await expect(page.getByRole('button', { name: 'Tap again to discard' })).toBeVisible();
  expect((await stored(page)).active).not.toBeNull();
  await page.getByRole('button', { name: 'Tap again to discard' }).click();
  const saved = await stored(page);
  expect(saved.active).toBeNull();
  expect(saved.logs).toHaveLength(0);
  await expect(page.locator('.rest')).toHaveCount(0);
});

test('rotation wraps back to the first session', async ({ page }) => {
  await makePlan(page, { days: 2 });
  for (const name of ['Full Body A', 'Full Body B']) {
    await startSession(page, name);
    await logSet(page, 0, { kg: 40, reps: 10 });
    await page.getByRole('button', { name: 'Finish workout' }).click();
  }
  expect((await stored(page)).next_session).toBe(0);
  await page.getByRole('button', { name: 'Done' }).click();
  await expect(page.locator('section.next h2')).toContainText('Full Body A');
});

test('any session can be started, and weights pre-fill from last time', async ({ page }) => {
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 80, reps: 8, rir: 2 });
  await logSet(page, 1, { kg: 80, reps: 7, rir: 1 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await page.getByRole('button', { name: 'Done' }).click();
  await startSession(page, 'Upper A');
  const card = page.locator('main section.ex-card').first();
  // Three ramp sets first, with nothing last time to line up with.
  await expect(card.locator('.prev')).toHaveText(['–', '–', '–', '80 × 8', '80 × 7', '–']);
  const kg = workingRows(page).getByLabel('Weight in kg');
  await expect(kg.nth(0)).toHaveValue('80');
  await expect(kg.nth(2)).toHaveValue('80');
  // 7 was inside the range, so every set aims one rep above the first set's 8.
  await expect(workingRows(page).getByLabel('Reps', { exact: true }).nth(0)).toHaveValue('9');
  await page.getByRole('button', { name: 'Finish workout' }).click();
  // Starting the last session out of order still moves the rotation on from it.
  await startSession(page, 'Lower B');
  await logSet(page, 0, { kg: 100, reps: 6 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  expect((await stored(page)).next_session).toBe(0);
});

test('one set is "1 set", not "1 sets"', async ({ page }) => {
  await startSession(page, 'Upper A');
  // No weight, so the summary's Tag prints the sets.
  await logSet(page, 0, { kg: 0, reps: 8 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await expect(page.locator('section.summary .tag-num')).toHaveText('1 set');
  await tab(page, 'Progress');
  await expect(page.locator('.workout-info').first()).toHaveText(/ · 1 set$/);
});

test('finishing shows a summary, and a heavier lift counts as a record', async ({ page }) => {
  await startSession(page, 'Upper A');
  await logSet(page, 0, { kg: 60, reps: 8, rir: 2 });
  await logSet(page, 1, { kg: 60, reps: 8, rir: 2 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  const summary = page.locator('section.summary');
  await expect(summary.getByRole('heading', { name: 'Workout complete' })).toBeVisible();
  // A first attempt has nothing to beat: the Tag prints what was lifted.
  await expect(summary.locator('.tag-num')).toHaveText('960 kg');
  await expect(summary.locator('.tag-sub')).toHaveText('Upper A · your 1st workout');
  // Zero minutes is left out of the line.
  await expect(summary.locator('.summary-line')).toHaveText('2 sets');
  await expect(summary.locator('ul.prs')).toHaveCount(0);
  await summary.getByRole('button', { name: 'Done' }).click();
  await expect(summary).toHaveCount(0);

  await startSession(page, 'Upper A');
  // Set 1, after two warm-ups, which it leaves skipped.
  await logSet(page, 2, { kg: 65, reps: 8, rir: 2 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  // A record takes the Tag: the set that beat it.
  await expect(summary.locator('.tag-num')).toHaveText('65 kg × 8');
  await expect(summary.locator('.tag-sub')).toHaveText('Bench Press · new record');
  await expect(summary.locator('.summary-line')).toHaveText('Upper A · your 2nd workout · 1 set · 520 kg');
  await expect(summary.locator('ul.prs li')).toHaveText(/Bench Press\s*est\. max 87 kg/);
});

test('one exercise is open at a time, and the list follows the sets', async ({ page }) => {
  await startSession(page, 'Upper A');
  const cards = page.locator('main section.ex-card');
  const total = (await stored(page)).active.exercises.reduce((n, e) => n + e.sets.length, 0);
  const bar = page.getByRole('progressbar', { name: 'Sets done' });
  await expect(bar).toHaveAttribute('aria-valuetext', `0 of ${total} sets`);
  await expect(cards.first()).toHaveClass(/current/);
  await expect(cards.nth(1)).toHaveClass(/folded/);
  await expect(page.getByRole('button', { name: 'Mark set done' })).toHaveCount(3);
  for (let i = 0; i < 3; i++) await logSet(page, i, { kg: 50, reps: 10 });
  await expect(bar).toHaveAttribute('aria-valuetext', `3 of ${total} sets`);
  // The first exercise is done, so it folds to a line and the next opens.
  await expect(cards.first()).toHaveClass(/complete/);
  await expect(cards.first()).toHaveClass(/folded/);
  await expect(cards.first().locator('.ex-line-sum')).toHaveText('3 sets · 50 kg × 10');
  await expect(cards.nth(1)).toHaveClass(/current/);
  await expect(page.getByRole('button', { name: 'Mark set done' }).first()).toHaveAttribute('aria-pressed', 'false');
  await expect(page.getByRole('button', { name: 'Finish workout' })).not.toHaveClass(/shimmer/);

  // Tapping a later exercise opens it, and the Tag follows.
  const third = await cards.nth(2).locator('h3').textContent();
  await cards.nth(2).locator('button.ex-line').click();
  await expect(cards.nth(2)).toHaveClass(/current/);
  await expect(page.locator('section.wk-tag .tag-sub')).toContainText(`Next: ${third}, set 1 of`);
  await logSet(page, 0, { kg: 30, reps: 10 });
  // Its next set stays up, rather than jumping back to the second exercise.
  await page.getByRole('button', { name: 'Skip rest' }).click();
  await expect(page.locator('section.wk-tag h2')).toHaveText(third);
  await expect(page.locator('section.wk-tag .tag-sub')).toContainText('Set 2 of');

  // A finished exercise can be reopened to fix a set.
  await cards.first().locator('button.ex-line').click();
  await expect(page.getByRole('button', { name: 'Mark set done' }).first()).toHaveAttribute('aria-pressed', 'true');
});

test('every workout starts with a warm-up for the day\'s lifts', async ({ page }) => {
  await stubDemos(page);
  await startSession(page, 'Upper A', { warmedUp: false });
  const warm = page.locator('main section.warm-card');
  await expect(warm).toHaveClass(/current/);
  await expect(page.locator('main section.ex-card').first()).toHaveClass(/folded/);
  await expect(warm.locator('.warm-name')).toHaveText(['Easy cardio', 'Arm circles', 'Incline push-up', 'Arm swings']);
  await expect(page.locator('section.wk-tag .tag-why')).toHaveText('Warm up first: about 8 min.');

  // Each move opens its sheet: the steps, and a demo where there is one.
  await warm.getByRole('button', { name: /^Arm circles/ }).click();
  const how = page.getByRole('dialog', { name: 'Arm circles' });
  await expect(how.locator('ol.how-steps li')).toHaveCount(3);
  await expect(how.locator('iframe[title="Arm circles demo"]')).toHaveCount(1);
  await expect(how.locator('section.ex-plan, section.ex-history')).toHaveCount(0);
  await how.getByRole('button', { name: 'Close' }).click();

  await warm.getByRole('button', { name: 'Warm-up done' }).click();
  await expect(warm).toHaveClass(/folded/);
  await expect(warm.locator('.ex-line-sum')).toHaveText('Done');
  await expect(page.locator('main section.ex-card').first()).toHaveClass(/current/);
  await expect(page.locator('section.wk-tag .tag-why')).not.toContainText('Warm up');
  expect((await stored(page)).active.warmed_up).toBe(true);

  // Done survives a reload, and the warm-up can be opened again.
  await page.reload();
  await expect(page.locator('main section.ex-card').first()).toHaveClass(/current/);
  await warm.locator('button.ex-line').click();
  await expect(warm).toHaveClass(/current/);
  await expect(warm.getByRole('button', { name: 'Warm-up done' })).toHaveCount(0);
});

test('going straight to a lift folds the warm-up away', async ({ page }) => {
  await startSession(page, 'Upper A', { warmedUp: false });
  const warm = page.locator('main section.warm-card');
  await page.locator('main section.ex-card').first().locator('button.ex-line').click();
  await expect(warm).toHaveClass(/folded/);
  await logSet(page, 0, { kg: 60, reps: 8 });
  await expect(warm.locator('.ex-line-sum')).toHaveText('4 parts · about 8 min');
  expect((await stored(page)).active.warmed_up).toBeUndefined();
});

test('the Tag keeps one height from set to rest', async ({ page }) => {
  await startSession(page, 'Upper A');
  const tag = page.locator('section.wk-tag');
  const before = (await tag.boundingBox()).height;
  await logSet(page, 0, { kg: 50, reps: 10 });
  await expect(page.getByRole('button', { name: 'Skip rest' })).toBeVisible();
  expect((await tag.boundingBox()).height).toBe(before);
});

test.describe('auto progression', () => {
  // Why this target, under the Tag's numbers.
  const why = (page) => page.locator('section.wk-tag .tag-why');

  test('a first attempt asks for a starting weight', async ({ page }) => {
    await startSession(page, 'Upper A');
    await expect(why(page)).toHaveText('First time: pick a weight you can lift 6–10 times.');
    await page.locator('summary', { hasText: 'Why these numbers?' }).click();
    await expect(page.locator('details.why p')).toHaveText(
      '3 sets of 6–10 reps. Stop each set with 1–3 reps left, meaning you could still have done that many more. Rest 2:00 between sets.',
    );
  });

  test('with bodyweight, sex and age, a first attempt starts from a guess', async ({ page }) => {
    await tab(page, 'Progress');
    await page.getByRole('button', { name: 'Body', exact: true }).click();
    await page.getByLabel('Value in kg').fill('80');
    await page.getByRole('button', { name: 'Add', exact: true }).click();
    const about = page.locator('section.about-you');
    await about.getByLabel('Sex').selectOption('Male');
    await about.getByLabel('Year of birth').fill(String(new Date().getFullYear() - 30));
    await about.getByLabel('Year of birth').blur();
    // Bench for a man of 80 kg aged 30: 55 kg once at the Beginner standard,
    // so 37.5 kg for 10 with 3 reps to spare.
    await startSession(page, 'Upper A');
    await doRampSets(page);
    await expect(workingRows(page).first().getByLabel('Weight in kg')).toHaveValue('37.5');
    await expect(workingRows(page).first().getByLabel('Reps', { exact: true })).toHaveValue('10');
    await expect(page.locator('section.wk-tag .tag-num')).toHaveText('37.5 kg × 10');
    await expect(why(page)).toHaveText(
      'First try, from your bodyweight, sex and age. Adjust after set 1.',
    );
    await expect(page.locator('.load-note')).toHaveText('Total weight, bar included.');
  });

  test('a new lift starts from a guess off a similar one already logged', async ({ page }) => {
    await startSession(page, 'Upper A');
    for (let i = 0; i < 3; i++) await logSet(page, i, { kg: 80, reps: 8, rir: 2 });
    await page.getByRole('button', { name: 'Finish workout' }).click();
    await page.getByRole('button', { name: 'Done' }).click();
    // Upper B opens with the incline dumbbell press, never done before.
    await startSession(page, 'Upper B');
    await expect(page.getByLabel('Weight in kg').first()).toHaveValue('28');
    await expect(page.locator('section.wk-tag .tag-num')).toHaveText('28 kg × 10');
    await expect(why(page)).toHaveText(
      'First try, from your Bench Press. Adjust after set 1.',
    );
    await expect(page.locator('.load-note')).toHaveText('Weight of one dumbbell.');
  });

  test('every set at the top of the range adds weight next time', async ({ page }) => {
    await startSession(page, 'Upper A');
    for (let i = 0; i < 3; i++) await logSet(page, i, { kg: 60, reps: 10, rir: 2 });
    await page.getByRole('button', { name: 'Finish workout' }).click();
    await page.getByRole('button', { name: 'Done' }).click();
    await expect(page.locator('section.next')).toBeVisible();
    await startSession(page, 'Upper A');
    await doRampSets(page);
    await expect(workingRows(page).first().getByLabel('Weight in kg')).toHaveValue('62.5');
    await expect(page.locator('section.wk-tag .tag-num')).toHaveText('62.5 kg × 6');
    await expect(why(page)).toHaveText('Up 2.5 kg: every set reached 10 last time.');
  });

  test('inside the range keeps the weight and adds a rep', async ({ page }) => {
    await startSession(page, 'Upper A');
    await logSet(page, 0, { kg: 60, reps: 8, rir: 2 });
    await page.getByRole('button', { name: 'Finish workout' }).click();
    await startSession(page, 'Upper A');
    await doRampSets(page);
    await expect(workingRows(page).first().getByLabel('Weight in kg')).toHaveValue('60');
    await expect(page.locator('section.wk-tag .tag-num')).toHaveText('60 kg × 9');
    await expect(why(page)).toHaveText('One more rep than last time.');
  });

  test('the next-up card previews the targets', async ({ page }) => {
    const saved = await stored(page);
    const bench = saved.plan.sessions[0].exercises[0];
    saved.logs = [{
      started_ms: Date.now() - 86_400_000,
      session_index: 0,
      session_name: 'Upper A',
      exercises: [{ planned: bench, sets: [{ weight_kg: 60, reps: 8, rir: 2, done: true }] }],
    }];
    await seed(page, saved);
    await tab(page, 'Today');
    await expect(page.locator('section.next ul.preview li').first()).toContainText('3 × 9 · 60 kg');
  });
});
