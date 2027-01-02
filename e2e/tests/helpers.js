import { test as base, expect } from '@playwright/test';

// Every test fails on a console error or uncaught exception (a wasm panic shows up
// as one), unless the test lists it in `allowedErrors`.
export const test = base.extend({
  allowedErrors: [[], { option: true }],
  page: async ({ page, allowedErrors }, use) => {
    const errors = [];
    page.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
    page.on('console', (m) => {
      if (m.type() === 'error') errors.push(`console: ${m.text()}`);
    });
    await use(page);
    const unexpected = errors.filter((e) => !allowedErrors.some((re) => re.test(e)));
    expect(unexpected, 'console errors or exceptions').toEqual([]);
  },
});
export { expect };

export const EQUIPMENT = ['Barbell', 'Dumbbells', 'Cable station', 'Machines', 'Pull-up bar', 'Bench'];

/** Opens the app. A phone browser's first visit starts on the home screen
 *  guide, which most tests skip as a visitor would. */
export async function open(page, path = '/', { guide = false } = {}) {
  await page.goto(path);
  if (guide) {
    await expect(page.locator('main.install')).toBeVisible();
    return;
  }
  // A workout in progress fills the screen instead of the tabs.
  await expect(page.locator('nav.tabs, main.workout, main.install')).toHaveCount(1);
  if (await page.locator('main.install').count()) await page.getByRole('button', { name: 'Continue in browser' }).click();
  await expect(page.locator('nav.tabs, main.workout')).toHaveCount(1);
  if (await page.locator('nav.tabs').count()) await expect(page.locator('nav.tabs button')).toHaveCount(4);
}

/** Switches tab, closing the settings sheet or minimising the workout first. */
export async function tab(page, name) {
  const sheet = page.getByRole('dialog', { name: 'Settings' });
  if (await sheet.isVisible()) {
    await sheet.getByRole('button', { name: 'Close' }).click();
    await expect(sheet).toBeHidden();
  }
  const minimise = page.getByRole('button', { name: 'Minimise workout' });
  if (await minimise.isVisible()) await minimise.click();
  await page.locator('nav.tabs button', { hasText: name }).click();
}

/** Answers the embedded demo player with an empty page, so tests stay offline. */
export async function stubDemos(page) {
  await page.route('https://www.youtube-nocookie.com/**', (route) =>
    route.fulfill({ contentType: 'text/html', body: '<!doctype html><title>Demo</title>' }),
  );
}

/** Back to the workout in progress from the bar above the tabs. */
export async function resume(page) {
  await page.locator('.wk-mini').click();
  await expect(page.locator('main.workout')).toBeVisible();
}

/** Opens the settings sheet (backup and storage). */
export async function settings(page) {
  await page.getByRole('button', { name: 'Settings' }).click();
  await expect(page.getByRole('dialog', { name: 'Settings' })).toBeVisible();
}

/** Picks the units in the settings sheet, which must be open. */
export async function setUnits(page, label) {
  const choice = page.getByRole('dialog', { name: 'Settings' }).getByRole('button', { name: label });
  await choice.click();
  await expect(choice).toHaveAttribute('aria-pressed', 'true');
}

export async function makePlan(page, { goal, days, minutes, sets, equipment } = {}) {
  await tab(page, 'Program');
  // Once a plan exists, the setup form folds away behind an Edit button.
  const edit = page.locator('.setup-head button[aria-expanded="false"]');
  if (await edit.count()) await edit.click();
  if (goal) await page.getByLabel('Goal').selectOption(goal);
  if (days) await page.getByLabel('Days per week').selectOption(String(days));
  if (minutes) await page.getByLabel('Session length').selectOption(String(minutes));
  if (sets || equipment) await moreOptions(page);
  if (sets) await page.getByLabel(/Weekly hard sets/).fill(String(sets));
  if (equipment) {
    for (const name of EQUIPMENT) {
      const box = page.getByLabel(name, { exact: true });
      if (equipment.includes(name)) await box.check();
      else await box.uncheck();
    }
  }
  await page.getByRole('button', { name: 'Make my plan' }).click();
  await expect(page.getByRole('heading', { name: 'Weekly volume' })).toBeVisible();
}

/** Unfolds the setup's rarely changed options: sets, equipment, focus, joints. */
export async function moreOptions(page) {
  const more = page.getByRole('button', { name: 'More options' });
  if ((await more.getAttribute('aria-expanded')) === 'false') await more.click();
}

export const stored = (page) => page.evaluate(() => JSON.parse(localStorage.getItem('gym-trainer')));

/** Replaces saved data, then reloads so the app starts from it. */
export async function seed(page, data) {
  await page.evaluate((json) => localStorage.setItem('gym-trainer', json), JSON.stringify(data));
  await page.reload();
  await expect(page.locator('nav.tabs button')).toHaveCount(4);
}

/** Starts the session card whose heading starts with `name`. Most tests are
 *  about the lifts, so the warm-up is marked done unless `warmedUp` is false. */
export async function startSession(page, name, { warmedUp = true } = {}) {
  await tab(page, 'Today');
  // A finish summary hides the sessions until Done.
  const done = page.locator('section.summary').getByRole('button', { name: 'Done' });
  if (await done.count()) await done.click();
  const card = page.locator('main section.next, main section.session-row').filter({ has: page.locator('h2', { hasText: name }) });
  await card.getByRole('button', { name: /^Start/ }).click();
  // The readiness check is optional: start without answering.
  await page.getByRole('dialog', { name: 'How do you feel?' }).getByRole('button', { name: 'Start workout' }).click();
  await expect(page.locator('h2.page')).toHaveText(name);
  if (warmedUp) await page.getByRole('button', { name: 'Warm-up done' }).click();
}

/** The open exercise's working set rows, warm-ups aside. */
export const workingRows = (page) =>
  page.locator('main section.ex-card.current .set:not(.head)').filter({ has: page.locator('.n', { hasText: /^\d+$/ }) });

/** Ticks the open exercise's warm-up rows, skipping each rest, so the Tag
 *  shows set 1. */
export async function doRampSets(page) {
  const warm = page.locator('main section.ex-card.current .set:not(.head)').filter({ has: page.locator('.n', { hasText: /^W$/ }) });
  const n = await warm.count();
  for (let i = 0; i < n; i++) {
    await warm.nth(i).getByRole('button', { name: 'Mark set done' }).click();
    await page.getByRole('button', { name: 'Skip rest' }).click();
  }
}

/** Fills one set row and ticks it. `kg` is the number typed, in `unit`. */
export async function logSet(page, index, { kg, reps, rir, unit = 'kg' }) {
  if (kg !== undefined) await page.getByLabel(`Weight in ${unit}`).nth(index).fill(String(kg));
  if (reps !== undefined) await page.getByLabel('Reps', { exact: true }).nth(index).fill(String(reps));
  if (rir !== undefined) await page.getByLabel('Reps in reserve').nth(index).fill(String(rir));
  await page.getByRole('button', { name: 'Mark set done' }).nth(index).click();
}

export const planned = (id, extra = {}) => ({
  exercise_id: id,
  sets: 3,
  rep_min: 6,
  rep_max: 10,
  rir_min: 1,
  rir_max: 3,
  rest_s: 120,
  ...extra,
});

export const workout = (started_ms, exercises, name = 'Upper A') => ({
  started_ms,
  session_index: 0,
  session_name: name,
  exercises: exercises.map(([id, sets]) => ({
    planned: planned(id),
    sets: sets.map(([weight_kg, reps, rir]) => ({ weight_kg, reps, rir, done: true })),
  })),
});

export const data = (extra = {}) => ({
  version: 1,
  settings: {
    goal: 'Hypertrophy',
    days: 4,
    session_minutes: 60,
    weekly_sets: 10,
    equipment: ['Barbell', 'Dumbbell', 'Cable', 'Machine', 'PullUpBar', 'Bench'],
  },
  plan: null,
  next_session: 0,
  logs: [],
  active: null,
  last_backup_ms: null,
  coach: { notes: [], chat: [] },
  updated_ms: 0,
  ...extra,
});

export const DAY = 24 * 60 * 60 * 1000;
