import { test, expect, open, tab, makePlan, moreOptions, stored, seed, startSession, logSet } from './helpers.js';

const block = (page) => page.locator('section.block');
const KNEE_HEAVY = ['back-squat', 'hack-squat', 'bulgarian-split-squat', 'goblet-squat', 'split-squat'];
const planIds = (saved) => saved.plan.sessions.flatMap((s) => s.exercises.map((e) => e.exercise_id));

async function editSetup(page) {
  await tab(page, 'Program');
  await page.getByRole('button', { name: 'Edit', exact: true }).click();
  await moreOptions(page);
}

test('a new plan starts week 1 of a 6-week block, and the format stays as before', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await expect(block(page).locator('h2')).toHaveText('Training week');
  await expect(block(page).locator('.tag-num')).toHaveText('1 of 6');
  await expect(block(page).locator('.tag-sub')).toHaveText('Week 6 is the deload');
  await expect(block(page).locator('ol.block-weeks li')).toHaveCount(6);
  const saved = await stored(page);
  expect(saved.plan.start_week).toBeGreaterThan(2900);
  // Default settings write no new keys, so older versions read them unchanged.
  expect(Object.keys(saved.settings).sort()).toEqual(['days', 'equipment', 'goal', 'session_minutes', 'weekly_sets']);
});

test('the deload week halves the sets, lightens the load and says why', async ({ page }) => {
  await open(page);
  await makePlan(page);
  const deload = block(page).getByRole('button', { name: 'Deload this week' });
  await deload.click();
  // One tap arms it; the second moves the block.
  await expect(block(page).locator('.tag-num')).toHaveText('1 of 6');
  await block(page).getByRole('button', { name: 'Tap again to confirm' }).click();
  await expect(block(page).locator('h2')).toHaveText('Deload week');
  await expect(block(page)).toContainText('half the sets, about 10% lighter');

  await tab(page, 'Today');
  await expect(page.locator('section.week')).toContainText('· Deload week');
  // The session card previews the lighter session that will start.
  const first = (await stored(page)).plan.sessions[0].exercises;
  const half = first.reduce((n, pe) => n + Math.ceil(pe.sets / 2), 0);
  await expect(page.locator('section.next .chips')).toContainText(`${half} sets`);
  await page.getByRole('button', { name: 'Start workout' }).click();
  const check = page.getByRole('dialog', { name: 'How do you feel?' });
  await expect(check).toContainText('Deload week: half the sets');
  await check.getByRole('button', { name: 'Start workout' }).click();
  await expect(page.locator('main.workout .advice')).toContainText('Deload week: half the sets');
  await page.getByRole('button', { name: 'Warm-up done' }).click();
  await expect(page.locator('section.wk-tag .tag-why')).toHaveText('Deload week: lighter, so fatigue drops.');
  const saved = await stored(page);
  expect(saved.active.deload).toBe(true);
  saved.active.exercises.forEach((e, i) => {
    const pe = saved.plan.sessions[0].exercises[i];
    expect(e.sets).toHaveLength(Math.ceil(pe.sets / 2));
    expect(e.planned.rir_min).toBe(pe.rir_min + 2);
  });
  await logSet(page, 0, { kg: 50, reps: 8 });
  await page.getByRole('button', { name: 'Finish workout' }).click();
  await page.getByRole('button', { name: 'Done' }).click();
  expect((await stored(page)).logs[0].deload).toBe(true);

  await tab(page, 'Program');
  await block(page).getByRole('button', { name: 'Skip it and start a new block' }).click();
  await block(page).getByRole('button', { name: 'Tap again to confirm' }).click();
  await expect(block(page).locator('.tag-num')).toHaveText('1 of 6');
});

test('a plan from before training blocks starts its first block on load', async ({ page }) => {
  await open(page);
  await makePlan(page);
  const saved = await stored(page);
  delete saved.plan.start_week;
  await seed(page, saved);
  expect((await stored(page)).plan.start_week).toBeGreaterThan(2900);
  await tab(page, 'Program');
  await expect(block(page).locator('.tag-num')).toHaveText('1 of 6');
});

test('the block length can be set', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await editSetup(page);
  await page.getByLabel('Training block').selectOption('4');
  await page.getByRole('button', { name: 'Make my plan' }).click();
  await expect(block(page).locator('.tag-num')).toHaveText('1 of 4');
  expect((await stored(page)).settings.block_weeks).toBe(4);
});

test('a focus muscle gets a higher target and more sets', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await editSetup(page);
  await page.getByRole('group', { name: 'Focus muscles' }).getByLabel('Chest').check();
  await page.getByRole('button', { name: 'Make my plan' }).click();
  await expect(page.locator('.setup-meta')).toHaveText('Build muscle · 4 days · 60 min · 10 sets per muscle · focus: Chest');
  await expect(page.locator('.good')).toHaveText('Every muscle meets its target, focus muscles included, at least twice a week.');
  const chest = page.locator('table.vol tr', { hasText: 'Chest' });
  await expect(chest).toContainText('focus');
  expect(Number(await chest.locator('.v').textContent())).toBeGreaterThanOrEqual(14);
  expect((await stored(page)).settings.focus).toEqual(['Chest']);
});

test('sparing the knees leaves out deep loaded knee bends and says which', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await editSetup(page);
  const joints = page.getByRole('group', { name: 'Joints to spare' });
  await expect(joints.locator('.hint')).toHaveText('Leaves out the exercises that load a joint most.');
  await joints.getByLabel('Knees').check();
  await expect(joints.locator('.hint')).toHaveText(
    'Leaves out: Back Squat, Hack Squat, Bulgarian Split Squat, Goblet Squat, Bodyweight Split Squat.',
  );
  await page.getByRole('button', { name: 'Make my plan' }).click();
  await expect(page.locator('.setup-meta')).toContainText('· sparing: Knees');
  const ids = planIds(await stored(page));
  for (const id of KNEE_HEAVY) expect(ids).not.toContain(id);
  expect(ids).toContain('leg-press');
});

test('a swap made on the Program screen lasts through new plans until forgotten', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await page.getByRole('button', { name: 'Swap Bench Press' }).click();
  const sheet = page.getByRole('dialog', { name: 'Swap exercise' });
  await expect(sheet).toContainText('Replaces it in every session, and in plans made later.');
  await sheet.getByRole('button', { name: /^Dumbbell Bench Press/ }).click();
  await expect(sheet).toBeHidden();
  let saved = await stored(page);
  expect(planIds(saved)).not.toContain('bench-press');
  expect(planIds(saved)).toContain('db-bench-press');
  expect(saved.settings.swaps).toEqual({ 'bench-press': 'db-bench-press' });

  await editSetup(page);
  const forget = page.getByRole('button', { name: 'Forget swap: Dumbbell Bench Press instead of Bench Press' });
  await expect(forget).toBeVisible();
  await page.getByRole('button', { name: 'Make my plan' }).click();
  expect(planIds(await stored(page))).not.toContain('bench-press');

  await editSetup(page);
  await forget.click();
  await expect(forget).toHaveCount(0);
  await page.getByRole('button', { name: 'Make my plan' }).click();
  saved = await stored(page);
  expect(saved.settings.swaps).toBeUndefined();
  expect(planIds(saved)).toContain('bench-press');
});

test('swapping for good during a workout changes the plan everywhere', async ({ page }) => {
  await open(page);
  await makePlan(page, { days: 3, minutes: 75 });
  const before = planIds(await stored(page)).filter((id) => id === 'back-squat').length;
  expect(before).toBeGreaterThan(0);
  await startSession(page, 'Full Body A');
  await page.getByRole('button', { name: 'Options for Back Squat' }).click();
  const sheet = page.getByRole('dialog', { name: 'Exercise options' });
  await sheet.getByRole('button', { name: 'Every time' }).click();
  await sheet.getByRole('button', { name: /^Goblet Squat/ }).click();
  const saved = await stored(page);
  expect(planIds(saved)).not.toContain('back-squat');
  expect(saved.settings.swaps).toEqual({ 'back-squat': 'goblet-squat' });
});

test('a split can be picked, and the days follow the ones it is laid out for', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await tab(page, 'Program');
  await page.getByRole('button', { name: 'Edit', exact: true }).click();
  const split = page.getByLabel('Split');
  const days = page.getByLabel('Days per week');
  await expect(split.locator('option')).toHaveText([
    'Auto',
    'Full body',
    'Upper/lower',
    'Push/pull/legs',
    'Push/pull/legs + upper/lower',
    'Arnold split',
    'Body part split',
    'PHUL',
    'PHAT',
  ]);
  await split.selectOption({ label: 'Body part split' });
  await expect(days).toHaveValue('5');
  await expect(days.locator('option:not([disabled])')).toHaveText(['5']);
  await expect(page.locator('.split-about')).toHaveText(/^One day each for chest, back/);
  await split.selectOption({ label: 'Push/pull/legs' });
  await expect(days).toHaveValue('5');
  await expect(days.locator('option:not([disabled])')).toHaveText(['3', '4', '5', '6']);
  await days.selectOption('4');
  await page.getByRole('button', { name: 'Make my plan' }).click();
  await expect(page.locator('.sess-head h3')).toHaveText(['Push A', 'Pull', 'Legs', 'Push B']);
  await expect(page.locator('.setup-meta')).toHaveText('Build muscle · Push/pull/legs · 4 days · 60 min · 10 sets per muscle');
  await expect(page.locator('.warn')).toContainText('Quads: trained 1x a week.');
  expect((await stored(page)).settings.split).toBe('PushPullLegs');
  // Editing again starts from the saved split.
  await page.getByRole('button', { name: 'Edit', exact: true }).click();
  await expect(split).toHaveValue('PushPullLegs');
});
