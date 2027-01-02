import AxeBuilder from '@axe-core/playwright';
import { test, expect, open, settings, makePlan, stored } from './helpers.js';

// The first visit from a phone's browser: how to put the app on the home
// screen, before there is a plan to lose. Browsers are told apart by their
// user agent, so each visitor here is a real one.
const IOS = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)';
const ANDROID = 'Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko)';
const UA = {
  safari18: `${IOS} Version/18.6 Mobile/15E148 Safari/604.1`,
  safari26: `${IOS} Version/26.1 Mobile/15E148 Safari/604.1`,
  ipad: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Safari/605.1.15',
  iosChrome: `${IOS} CriOS/143.0.7499.38 Mobile/15E148 Safari/604.1`,
  iosFirefox: `${IOS} FxiOS/146.0 Mobile/15E148 Safari/605.1.15`,
  iosInstagram: `${IOS} Mobile/15E148 Instagram 410.0.0.29.70 (iPhone14,5; iOS 18_6; en_AU; scale=3.00)`,
  chrome: `${ANDROID} Chrome/143.0.0.0 Mobile Safari/537.36`,
  samsung: `${ANDROID} SamsungBrowser/29.0 Chrome/136.0.0.0 Mobile Safari/537.36`,
  firefox: 'Mozilla/5.0 (Android 15; Mobile; rv:146.0) Gecko/146.0 Firefox/146.0',
  androidFacebook:
    'Mozilla/5.0 (Linux; Android 15; Pixel 7 Build/AP4A; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/143.0.0.0 Mobile Safari/537.36 [FB_IAB/FB4A;FBAV/540.0.0.0;]',
  mac: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36',
};

const guide = (page) => page.locator('main.install');
const steps = (page) => guide(page).locator('ol > li');
const skip = (page) => page.getByRole('button', { name: 'Continue in browser' });

/** Pretends to be `ua` on a device with `touch` points. */
const become = (page, ua, touch = 5) =>
  page.addInitScript(
    ([ua, touch]) => {
      Object.defineProperty(navigator, 'userAgent', { get: () => ua });
      Object.defineProperty(navigator, 'maxTouchPoints', { get: () => touch });
    },
    [ua, touch],
  );

/** Chrome offering its install dialog, answered with `outcome`. */
const offer = (page, outcome) =>
  page.evaluate((outcome) => {
    const ev = new Event('beforeinstallprompt', { cancelable: true });
    ev.prompt = async () => {
      window.__prompted = (window.__prompted ?? 0) + 1;
      if (outcome === 'accepted') setTimeout(() => window.dispatchEvent(new Event('appinstalled')), 50);
      return { outcome };
    };
    ev.userChoice = Promise.resolve({ outcome });
    window.dispatchEvent(ev);
  }, outcome);

test.describe('each browser gets its own steps', () => {
  const cases = [
    ['safari18', ['Tap Share', 'Tap Add to Home Screen', 'Tap Add']],
    ['safari26', ['Tap the ••• button', 'Tap Share', 'Tap Add to Home Screen', 'Tap Add']],
    ['ipad', ['Tap Share', 'Tap Add to Home Screen', 'Tap Add']],
    ['iosChrome', ['Tap Share', 'Tap Add to Home Screen', 'Tap Add']],
    ['iosFirefox', ['Open the browser menu', 'Tap Share', 'Tap Add to Home Screen', 'Tap Add']],
    ['chrome', ['Tap the ⋮ menu', 'Tap Add to home screen', 'Open Next Set']],
    ['samsung', ['Tap the ☰ menu', 'Tap Add page to', 'Open Next Set']],
    ['firefox', ['Tap the ⋮ menu', 'Tap Add app to Home screen', 'Open Next Set']],
    ['iosInstagram', ['Copy the link', 'Open Safari', 'Paste the link']],
    ['androidFacebook', ['Copy the link', 'Open Chrome', 'Paste the link']],
  ];
  for (const [who, want] of cases) {
    test(who, async ({ page }) => {
      await become(page, UA[who]);
      await open(page, '/', { guide: true });
      await expect(steps(page).locator('strong')).toHaveText(want);
    });
  }
});

test('a computer goes straight to the app, with nothing about it in Settings', async ({ page }) => {
  await become(page, UA.mac, 0);
  await page.goto('/');
  await expect(page.locator('nav.tabs button')).toHaveCount(4);
  await settings(page);
  await expect(page.getByRole('heading', { name: 'Home screen app' })).toHaveCount(0);
});

test('the installed app never shows the guide', async ({ page }) => {
  await page.addInitScript(() => {
    const real = window.matchMedia.bind(window);
    window.matchMedia = (q) => (q.includes('display-mode') ? { matches: q.includes('standalone'), media: q } : real(q));
  });
  await page.goto('/');
  await expect(page.locator('nav.tabs button')).toHaveCount(4);
  await settings(page);
  await expect(page.getByRole('heading', { name: 'Home screen app' })).toHaveCount(0);
});

test('someone who leaves and comes back sees it again until they skip it', async ({ page }) => {
  await open(page, '/', { guide: true });
  await page.reload();
  await expect(guide(page)).toBeVisible();
  await skip(page).click();
  await expect(page.getByRole('button', { name: 'Make my plan' })).toBeVisible();
  await page.reload();
  await expect(page.locator('nav.tabs button')).toHaveCount(4);
  await expect(guide(page)).toHaveCount(0);
});

test('someone who already has a plan is not interrupted', async ({ page }) => {
  await open(page);
  await makePlan(page);
  await page.evaluate(() => localStorage.removeItem('gym-trainer-install-guide'));
  await page.reload();
  await expect(page.locator('nav.tabs button')).toHaveCount(4);
  await expect(guide(page)).toHaveCount(0);
});

test('an iPhone visitor is told that a plan made here stays here; Android is not', async ({ page }, info) => {
  await open(page, '/', { guide: true });
  const note = guide(page).getByText("A plan you make in this browser won't move to the app.");
  if (info.project.name !== 'iphone-webkit') return expect(note).toHaveCount(0);
  // Beside the way out, without scrolling.
  await expect(note).toBeInViewport({ ratio: 1 });
});

test.describe('Android install button', () => {
  test.beforeEach(({ page }) => become(page, UA.chrome));
  const button = (page) => page.getByRole('button', { name: 'Install app' });

  test('appears when Chrome allows it, and installing ends on where to find the app', async ({ page }) => {
    await open(page, '/', { guide: true });
    await expect(button(page)).toHaveCount(0);
    await offer(page, 'accepted');
    await expect(guide(page).getByText('Tap Install app below.')).toBeVisible();
    await button(page).click();
    await expect(page.getByRole('heading', { name: 'Next Set is installed' })).toBeVisible();
    await expect(button(page)).toHaveCount(0);
    expect(await page.evaluate(() => window.__prompted)).toBe(1);
    await page.reload();
    await expect(guide(page)).toHaveCount(0);
  });

  test('saying no to Chrome leaves the steps', async ({ page }) => {
    await open(page, '/', { guide: true });
    await offer(page, 'dismissed');
    await button(page).click();
    await expect(button(page)).toHaveCount(0);
    await expect(steps(page)).toHaveCount(3);
  });
});

test.describe('inside another app', () => {
  test.beforeEach(({ page }) => become(page, UA.iosInstagram));

  test('copies the link', async ({ page }) => {
    await page.addInitScript(() =>
      Object.defineProperty(navigator, 'clipboard', { value: { writeText: async (t) => void (window.__copied = t) } }),
    );
    await open(page, '/?utm_source=ig', { guide: true });
    await page.getByRole('button', { name: 'Copy link' }).click();
    await expect(page.getByRole('status')).toHaveText('Link copied.');
    expect(await page.evaluate(() => window.__copied)).toBe('http://127.0.0.1:4173/');
  });

  test('shows the link to copy by hand when copying is blocked', async ({ page }) => {
    await page.addInitScript(() => Object.defineProperty(navigator, 'clipboard', { value: undefined }));
    await open(page, '/', { guide: true });
    await page.getByRole('button', { name: 'Copy link' }).click();
    await expect(page.getByRole('status')).toContainText("Couldn't copy");
    await expect(page.getByText('http://127.0.0.1:4173/')).toBeVisible();
  });
});

test('from Settings on an iPhone with a plan, the backup comes first', async ({ page }) => {
  await become(page, UA.safari18);
  await open(page);
  await makePlan(page);
  await settings(page);
  await page.getByRole('button', { name: 'Show me how' }).click();
  await expect(steps(page).locator('strong')).toHaveText([
    'Export a backup',
    'Tap Share',
    'Tap Add to Home Screen',
    'Tap Add',
    'Import the backup',
  ]);
  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Export backup' }).click();
  expect((await download).suggestedFilename()).toMatch(/^next-set-backup-.*\.json$/);
  await expect(page.getByRole('status')).toHaveText('Backup saved.');
  expect((await stored(page)).last_backup_ms).toBeTruthy();
  await page.getByRole('button', { name: 'Back to Settings' }).click();
  await expect(page.getByRole('dialog', { name: 'Settings' })).toBeVisible();
});

for (const [width, height] of [[320, 568], [390, 664], [844, 390], [820, 1180]]) {
  test(`fits ${width}x${height}, with the way out always on screen`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    for (const who of ['safari26', 'chrome', 'iosInstagram']) {
      const visit = await page.context().newPage();
      await visit.setViewportSize({ width, height });
      await become(visit, UA[who]);
      await open(visit, '/', { guide: true });
      await expect(skip(visit)).toBeInViewport({ ratio: 1 });
      expect(await visit.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
      await visit.close();
    }
  });
}

test('reads well to a screen reader and passes axe', async ({ page, browserName }) => {
  await open(page, '/', { guide: true });
  await expect(page.getByRole('heading', { level: 1 })).toBeFocused();
  test.skip(browserName !== 'chromium', 'axe scan runs once, in Chromium');
  await page.evaluate(() => Promise.all(document.getAnimations().map((a) => a.finished)));
  const { violations } = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  expect(violations).toEqual([]);
});
