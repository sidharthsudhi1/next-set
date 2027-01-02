import fs from 'node:fs';
import path from 'node:path';
import { test, expect, open, tab, makePlan, stored } from './helpers.js';

const CACHE = 'gym-trainer-v2';
const UPDATE_PORT = { chromium: 4175, webkit: 4176 };
const pngSize = (buf) => [buf.readUInt32BE(16), buf.readUInt32BE(20)];

/** Waits until the service worker controls the page and has cached the build. */
async function waitForOfflineReady(page) {
  await page.evaluate(() => navigator.serviceWorker.ready);
  await expect
    .poll(() =>
      page.evaluate(async (name) => {
        const keys = await (await caches.open(name)).keys();
        return !!navigator.serviceWorker.controller && keys.some((r) => r.url.endsWith('_bg.wasm'));
      }, CACHE),
    )
    .toBe(true);
}

const cachedPaths = (page) =>
  page.evaluate(async (name) => (await (await caches.open(name)).keys()).map((r) => new URL(r.url).pathname), CACHE);

test('manifest and icons are valid', async ({ page, request }) => {
  await open(page);
  const manifestUrl = new URL(await page.locator('link[rel=manifest]').getAttribute('href'), page.url()).href;
  const manifest = await (await request.get(manifestUrl)).json();
  expect(manifest).toMatchObject({ name: 'Zero-One', display: 'standalone', start_url: './', scope: './' });
  expect(manifest.icons.map((i) => `${i.sizes} ${i.purpose}`).sort()).toEqual(['192x192 any', '512x512 any', '512x512 maskable']);
  for (const icon of manifest.icons) {
    const res = await request.get(new URL(icon.src, manifestUrl).href);
    expect(res.ok()).toBe(true);
    expect(pngSize(await res.body()).join('x')).toBe(icon.sizes);
  }
  const touchHref = await page.locator('link[rel=apple-touch-icon]').getAttribute('href');
  const touch = await request.get(new URL(touchHref, page.url()).href);
  expect(pngSize(await touch.body())).toEqual([180, 180]);
});

test('a shared link has a preview image, which is not kept offline', async ({ page, request }) => {
  await open(page);
  const meta = (name) => page.locator(`meta[property="${name}"]`).getAttribute('content');
  const image = new URL(await meta('og:image'));
  expect(image.protocol).toBe('https:');
  const file = path.posix.basename(image.pathname);
  const res = await request.get(new URL(file, page.url()).href);
  expect(res.ok()).toBe(true);
  expect(pngSize(await res.body()).map(String)).toEqual([await meta('og:image:width'), await meta('og:image:height')]);
  await waitForOfflineReady(page);
  expect(await cachedPaths(page)).not.toContain(`/${file}`);
});

test.describe('install (Chromium)', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'Uses Chrome DevTools APIs');

  test('Chrome considers it installable', async ({ page }) => {
    await open(page);
    await waitForOfflineReady(page);
    const cdp = await page.context().newCDPSession(page);
    const { installabilityErrors } = await cdp.send('Page.getInstallabilityErrors');
    expect(installabilityErrors).toEqual([]);
    const { errors } = await cdp.send('Page.getAppManifest');
    expect(errors).toEqual([]);
  });
});

test.describe('offline and updates', () => {
  test('works offline after the first visit', async ({ page, context }) => {
    await open(page);
    await waitForOfflineReady(page);
    await context.setOffline(true);
    await page.reload();
    await expect(page.locator('nav.tabs button')).toHaveCount(4);
    await makePlan(page);
    await tab(page, 'Today');
    await expect(page.locator('section.next')).toBeVisible();
    await context.setOffline(false);
  });

  test('works from a /gym-trainer/ subpath, offline too', async ({ page, context }) => {
    await open(page, 'http://127.0.0.1:4174/gym-trainer/');
    await makePlan(page);
    expect((await stored(page)).plan.sessions).toHaveLength(4);
    await waitForOfflineReady(page);
    const scope = await page.evaluate(async () => (await navigator.serviceWorker.ready).scope);
    expect(scope).toBe('http://127.0.0.1:4174/gym-trainer/');
    await context.setOffline(true);
    await page.reload();
    await tab(page, 'Today');
    await expect(page.locator('section.next')).toBeVisible();
    await context.setOffline(false);
  });

  test('a new build arrives on the next open, offline stays intact, old files are cleared', async ({ page, context, browserName }) => {
    const site = path.resolve(`.update-site-${browserName}`);
    const url = `http://127.0.0.1:${UPDATE_PORT[browserName]}/`;
    fs.rmSync(site, { recursive: true, force: true });
    fs.cpSync(path.resolve('../app/dist'), site, { recursive: true });
    await open(page, url);
    await waitForOfflineReady(page);

    // Ship a "new build": a stylesheet with a new hashed name, as Trunk would.
    const indexPath = path.join(site, 'index.html');
    const html = fs.readFileSync(indexPath, 'utf8');
    const oldCss = html.match(/href="\/(style-[0-9a-f]+\.css)"/)[1];
    const css = fs.readFileSync(path.join(site, oldCss), 'utf8');
    fs.writeFileSync(path.join(site, 'style-new.css'), `${css}\n.top h1 { letter-spacing: 3px; }\n`);
    fs.writeFileSync(indexPath, html.replace(/href="\/style-[0-9a-f]+\.css"( integrity="[^"]*")?/, 'href="/style-new.css"'));

    // First open after the deploy: instant start from cache, update fetched in the background.
    await page.reload();
    await expect(page.locator('link[rel=stylesheet]')).toHaveAttribute('href', `/${oldCss}`);
    await expect
      .poll(() =>
        page.evaluate(async (name) => (await (await (await caches.open(name)).match('/')).text()).includes('style-new.css'), CACHE),
      )
      .toBe(true);

    // Second open: the new build, complete in the cache, old stylesheet gone.
    await page.reload();
    await expect(page.locator('.top h1')).toHaveCSS('letter-spacing', '3px');
    const cached = await cachedPaths(page);
    expect(cached).toContain('/style-new.css');
    expect(cached).not.toContain(`/${oldCss}`);

    await context.setOffline(true);
    await page.reload();
    await expect(page.locator('.top h1')).toHaveCSS('letter-spacing', '3px');
    await makePlan(page);
    await context.setOffline(false);
  });
});
