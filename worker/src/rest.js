// Rest alerts: when a set is ticked, the app asks for a push at the end of
// the rest, so the phone alerts even when it is locked and the app can't run.
// One Durable Object holds the one alert waiting (there is one athlete), and
// its alarm fires to the second.

import { fromB64u, pushRequest } from './push.js';

export const REST_LIMITS = { body: 4_000, seconds: 900, title: 60, text: 200 };

// Only real push services, so this Worker can't be made to post anywhere else.
const PUSH_HOSTS = ['web.push.apple.com', 'fcm.googleapis.com', 'updates.push.services.mozilla.com'];
const pushHost = (host) => PUSH_HOSTS.includes(host) || host.endsWith('.notify.windows.com');

const bytes = (s, n) => {
  try {
    return typeof s === 'string' && fromB64u(s).length === n;
  } catch {
    return false;
  }
};

/** The validated alert, or a string saying what is wrong with it. */
export function validateRest(data) {
  const { subscription, seconds, title, body } = data ?? {};
  if (!Number.isInteger(seconds) || seconds < 1 || seconds > REST_LIMITS.seconds) return 'bad seconds';
  if (typeof title !== 'string' || title.length === 0 || title.length > REST_LIMITS.title) return 'bad title';
  if (typeof body !== 'string' || body.length > REST_LIMITS.text) return 'bad body';
  let url;
  try {
    url = new URL(subscription?.endpoint);
  } catch {
    return 'push address not allowed';
  }
  if (url.protocol !== 'https:' || !pushHost(url.hostname)) return 'push address not allowed';
  const { p256dh, auth } = subscription.keys ?? {};
  if (!bytes(p256dh, 65) || !bytes(auth, 16)) return 'bad subscription keys';
  return { subscription: { endpoint: url.href, keys: { p256dh, auth } }, seconds, title, body };
}

export class RestAlarm {
  constructor(ctx, env) {
    this.storage = ctx.storage;
    this.env = env;
  }

  /** PUT with a validated alert sets it (replacing any other); DELETE cancels. */
  async fetch(request) {
    if (request.method === 'PUT') {
      const { subscription, seconds, title, body } = await request.json();
      await this.storage.put('alert', { subscription, title, body });
      await this.storage.setAlarm(Date.now() + seconds * 1000);
    } else {
      await this.storage.deleteAlarm();
      await this.storage.delete('alert');
    }
    return new Response(null, { status: 204 });
  }

  async alarm() {
    const alert = await this.storage.get('alert');
    if (!alert) return;
    // Forgotten first: a late retry of a rest alert would only confuse.
    await this.storage.delete('alert');
    const keys = {
      publicKey: this.env.VAPID_PUBLIC_KEY,
      privateKey: this.env.VAPID_PRIVATE_KEY,
      subject: this.env.VAPID_SUBJECT,
    };
    const res = await fetch(await pushRequest(alert.subscription, { title: alert.title, body: alert.body }, keys));
    // Only the status: the alert's text stays out of the logs.
    if (!res.ok) console.log(`rest alert: push service answered ${res.status}`);
  }
}
