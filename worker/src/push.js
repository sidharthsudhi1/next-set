// Web Push from the Worker with nothing but Web Crypto: the message is
// encrypted for one phone (RFC 8291, aes128gcm), and the request is signed
// with this server's VAPID key (RFC 8292), so the push service (Apple's,
// Google's) can pass it on but never read it.

const text = (s) => new TextEncoder().encode(s);
const join = (...parts) => {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
};

export function fromB64u(s) {
  const bin = atob(s.replace(/-/g, '+').replace(/_/g, '/'));
  return Uint8Array.from(bin, (c) => c.charCodeAt(0));
}

export function toB64u(bytes) {
  let bin = '';
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/** A P-256 private key from its base64url `d`, with the public key it pairs with. */
function privateKey(publicKey, privateKey, algorithm, usages) {
  const pub = fromB64u(publicKey);
  const jwk = { kty: 'EC', crv: 'P-256', d: privateKey, x: toB64u(pub.slice(1, 33)), y: toB64u(pub.slice(33, 65)) };
  return crypto.subtle.importKey('jwk', jwk, { name: algorithm, namedCurve: 'P-256' }, false, usages);
}

async function hkdf(salt, ikm, info, bytes) {
  const key = await crypto.subtle.importKey('raw', ikm, 'HKDF', false, ['deriveBits']);
  return new Uint8Array(await crypto.subtle.deriveBits({ name: 'HKDF', hash: 'SHA-256', salt, info }, key, bytes * 8));
}

/**
 * The aes128gcm body for one push: a header, then the message as a single
 * record. `fixed` (salt and server key pair) is only for testing against the
 * RFC's example; normally both are new for every message.
 */
export async function encrypt(message, { p256dh, auth }, fixed = {}) {
  const ua = fromB64u(p256dh);
  let serverPublic;
  let serverPrivate;
  if (fixed.server) {
    serverPublic = fromB64u(fixed.server.publicKey);
    serverPrivate = await privateKey(fixed.server.publicKey, fixed.server.privateKey, 'ECDH', ['deriveBits']);
  } else {
    const pair = await crypto.subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, false, ['deriveBits']);
    serverPublic = new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey));
    serverPrivate = pair.privateKey;
  }
  const salt = fixed.salt ?? crypto.getRandomValues(new Uint8Array(16));

  const uaKey = await crypto.subtle.importKey('raw', ua, { name: 'ECDH', namedCurve: 'P-256' }, false, []);
  const ecdh = new Uint8Array(await crypto.subtle.deriveBits({ name: 'ECDH', public: uaKey }, serverPrivate, 256));
  const ikm = await hkdf(fromB64u(auth), ecdh, join(text('WebPush: info\0'), ua, serverPublic), 32);
  const cek = await hkdf(salt, ikm, text('Content-Encoding: aes128gcm\0'), 16);
  const nonce = await hkdf(salt, ikm, text('Content-Encoding: nonce\0'), 12);

  const key = await crypto.subtle.importKey('raw', cek, 'AES-GCM', false, ['encrypt']);
  // One record, so it is also the last: the message, then the 0x02 delimiter.
  const plain = join(typeof message === 'string' ? text(message) : message, new Uint8Array([2]));
  const sealed = new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv: nonce }, key, plain));
  // Header: salt, record size 4096, key id length, key id (the server's public key).
  const header = join(salt, new Uint8Array([0, 0, 16, 0, serverPublic.length]), serverPublic);
  return join(header, sealed);
}

/** The Authorization header for a push to `endpoint`, valid for 12 hours. */
export async function vapid(endpoint, { publicKey, privateKey: d, subject }, nowS = Math.floor(Date.now() / 1000)) {
  const part = (obj) => toB64u(text(JSON.stringify(obj)));
  const unsigned = `${part({ typ: 'JWT', alg: 'ES256' })}.${part({
    aud: new URL(endpoint).origin,
    exp: nowS + 12 * 3600,
    sub: subject,
  })}`;
  const key = await privateKey(publicKey, d, 'ECDSA', ['sign']);
  const sig = new Uint8Array(await crypto.subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, key, text(unsigned)));
  return `vapid t=${unsigned}.${toB64u(sig)}, k=${publicKey}`;
}

/**
 * The request that delivers `message` (an object, sent as JSON) to one
 * subscription. A rest alert is no use late, so the push service drops it
 * after a minute.
 */
export async function pushRequest(subscription, message, keys) {
  const body = await encrypt(JSON.stringify(message), subscription.keys);
  return new Request(subscription.endpoint, {
    method: 'POST',
    headers: {
      TTL: '60',
      Urgency: 'high',
      'Content-Encoding': 'aes128gcm',
      'Content-Type': 'application/octet-stream',
      Authorization: await vapid(subscription.endpoint, keys),
    },
    body,
  });
}

/** A new VAPID key pair, named as the Worker's secrets (see the README). */
export async function vapidKeys() {
  const pair = await crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign']);
  const pub = new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey));
  const { d } = await crypto.subtle.exportKey('jwk', pair.privateKey);
  return { VAPID_PUBLIC_KEY: toB64u(pub), VAPID_PRIVATE_KEY: d };
}
