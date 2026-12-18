// Offline support. Opens instantly from cache, then refreshes in the background.
// A new build is cached in full before it replaces the old one, so the app
// never ends up half-updated when the gym has no signal.
const CACHE = 'gym-trainer-v2';
const SCOPE = self.registration.scope;

async function refresh() {
  const res = await fetch(SCOPE, { cache: 'no-store' });
  if (!res.ok) return;
  const html = await res.clone().text();
  const urls = [...html.matchAll(/(?:href|src)="([^"#]+)"/g)]
    .map((m) => new URL(m[1], SCOPE).href)
    .filter((u) => u.startsWith(SCOPE));
  const cache = await caches.open(CACHE);
  // Build files have hashed names, so anything already cached is current.
  for (const url of urls) {
    if (!(await cache.match(url))) await cache.add(url);
  }
  await cache.put(SCOPE, res);
  const keep = new Set([SCOPE, ...urls]);
  for (const req of await cache.keys()) {
    if (!keep.has(req.url)) await cache.delete(req);
  }
}

self.addEventListener('install', (event) => {
  self.skipWaiting();
  event.waitUntil(refresh());
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((names) => Promise.all(names.filter((n) => n !== CACHE).map((n) => caches.delete(n))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener('fetch', (event) => {
  const req = event.request;
  if (req.method !== 'GET' || !req.url.startsWith(SCOPE)) return;
  if (req.mode === 'navigate') {
    event.waitUntil(refresh().catch(() => {}));
    event.respondWith(caches.match(SCOPE).then((hit) => hit || fetch(req)));
    return;
  }
  event.respondWith(caches.match(req).then((hit) => hit || fetch(req)));
});

// A rest alert from the coach server (worker/src/rest.js). iPhones take back
// the permission when a push shows nothing, so every push shows at once. It
// replaces the workout notification; some phones ignore `tag`, so the old one
// is closed by hand first.
self.addEventListener('push', (event) => {
  let message = {};
  try {
    message = event.data?.json() ?? {};
  } catch {
    // Not JSON: show the plain alert.
  }
  event.waitUntil(
    (async () => {
      for (const n of await self.registration.getNotifications({ tag: 'workout' })) n.close();
      await self.registration.showNotification(message.title || 'Rest over', {
        body: message.body || '',
        tag: 'workout',
        renotify: true,
        icon: new URL('icons/icon-192.png', SCOPE).href,
      });
    })(),
  );
});

// A tap on a notification opens the app, back at the workout.
self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  event.waitUntil(
    self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then((open) => {
      const app = open.find((c) => c.url.startsWith(SCOPE));
      return app ? app.focus() : self.clients.openWindow(SCOPE);
    }),
  );
});
