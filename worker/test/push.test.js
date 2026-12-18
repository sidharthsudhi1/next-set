import { test } from 'node:test';
import assert from 'node:assert/strict';
import { encrypt, fromB64u, pushRequest, toB64u, vapid, vapidKeys } from '../src/push.js';

// RFC 8291, section 5 and appendix A.
const RFC = {
  plaintext: 'When I grow up, I want to be a watermelon',
  auth: 'BTBZMqHH6r4Tts7J_aSIgg',
  uaPublic: 'BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4',
  uaPrivate: 'q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94',
  asPublic: 'BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8',
  asPrivate: 'yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw',
  salt: 'DGv6ra1nlYgDCS1FRnbzlw',
  body:
    'DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml' +
    'mlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPT' +
    'pK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN',
};
const subscription = { endpoint: 'https://web.push.apple.com/QGuQyavXutnMH9', keys: { p256dh: RFC.uaPublic, auth: RFC.auth } };
// A VAPID key pair: the RFC's sender keys will do.
const keys = { publicKey: RFC.asPublic, privateKey: RFC.asPrivate, subject: 'https://sidharthsudhi1.github.io/next-set/' };

/** Undoes `encrypt` the way the phone does, with the RFC's receiver key. */
async function decrypt(body) {
  const salt = body.slice(0, 16);
  const idlen = body[20];
  const asPublic = body.slice(21, 21 + idlen);
  const ua = fromB64u(RFC.uaPublic);
  const priv = await crypto.subtle.importKey(
    'jwk',
    { kty: 'EC', crv: 'P-256', d: RFC.uaPrivate, x: toB64u(ua.slice(1, 33)), y: toB64u(ua.slice(33)) },
    { name: 'ECDH', namedCurve: 'P-256' },
    false,
    ['deriveBits'],
  );
  const pub = await crypto.subtle.importKey('raw', asPublic, { name: 'ECDH', namedCurve: 'P-256' }, false, []);
  const ecdh = new Uint8Array(await crypto.subtle.deriveBits({ name: 'ECDH', public: pub }, priv, 256));
  const hkdf = async (salt, ikm, info, bytes) => {
    const k = await crypto.subtle.importKey('raw', ikm, 'HKDF', false, ['deriveBits']);
    return new Uint8Array(await crypto.subtle.deriveBits({ name: 'HKDF', hash: 'SHA-256', salt, info }, k, bytes * 8));
  };
  const text = (s) => new TextEncoder().encode(s);
  const ikm = await hkdf(fromB64u(RFC.auth), ecdh, new Uint8Array([...text('WebPush: info\0'), ...ua, ...asPublic]), 32);
  const cek = await hkdf(salt, ikm, text('Content-Encoding: aes128gcm\0'), 16);
  const nonce = await hkdf(salt, ikm, text('Content-Encoding: nonce\0'), 12);
  const key = await crypto.subtle.importKey('raw', cek, 'AES-GCM', false, ['decrypt']);
  const plain = new Uint8Array(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: nonce }, key, body.slice(21 + idlen)));
  assert.equal(plain.at(-1), 2, 'the last record ends with the 0x02 delimiter');
  return new TextDecoder().decode(plain.slice(0, -1));
}

test('base64url round-trips without padding', () => {
  assert.equal(toB64u(fromB64u(RFC.asPublic)), RFC.asPublic);
  assert.equal(fromB64u(RFC.asPublic).length, 65);
  assert.equal(toB64u(new Uint8Array([251, 255])), '-_8');
});

test('encrypt reproduces the RFC 8291 example byte for byte', async () => {
  const body = await encrypt(RFC.plaintext, subscription.keys, {
    salt: fromB64u(RFC.salt),
    server: { publicKey: RFC.asPublic, privateKey: RFC.asPrivate },
  });
  assert.equal(toB64u(body), RFC.body);
});

test('encrypt uses a fresh key and salt each time, and the phone can read it', async () => {
  const a = await encrypt('Rest over', subscription.keys);
  const b = await encrypt('Rest over', subscription.keys);
  assert.notEqual(toB64u(a.slice(0, 16)), toB64u(b.slice(0, 16)));
  assert.notEqual(toB64u(a.slice(21, 86)), toB64u(b.slice(21, 86)));
  assert.equal(await decrypt(a), 'Rest over');
  assert.equal(await decrypt(b), 'Rest over');
});

test('vapid signs a JWT for the push service origin, at most a day ahead', async () => {
  const now = 1_800_000_000;
  const header = await vapid(subscription.endpoint, keys, now);
  const m = header.match(/^vapid t=([\w-]+)\.([\w-]+)\.([\w-]+), k=([\w-]+)$/);
  assert.ok(m, header);
  const json = (s) => JSON.parse(new TextDecoder().decode(fromB64u(s)));
  assert.deepEqual(json(m[1]), { typ: 'JWT', alg: 'ES256' });
  const claims = json(m[2]);
  assert.equal(claims.aud, 'https://web.push.apple.com');
  assert.equal(claims.sub, keys.subject);
  assert.ok(claims.exp > now && claims.exp <= now + 24 * 3600, `exp ${claims.exp}`);
  assert.equal(m[4], keys.publicKey);
  const pub = await crypto.subtle.importKey('raw', fromB64u(keys.publicKey), { name: 'ECDSA', namedCurve: 'P-256' }, false, ['verify']);
  const ok = await crypto.subtle.verify(
    { name: 'ECDSA', hash: 'SHA-256' },
    pub,
    fromB64u(m[3]),
    new TextEncoder().encode(`${m[1]}.${m[2]}`),
  );
  assert.ok(ok, 'the signature checks out with the public key');
});

test('pushRequest posts the encrypted message with a short TTL and high urgency', async () => {
  const req = await pushRequest(subscription, { title: 'Rest over', body: 'Bench Press, set 2 of 3 · 60 kg × 8' }, keys);
  assert.equal(req.method, 'POST');
  assert.equal(req.url, subscription.endpoint);
  assert.equal(req.headers.get('TTL'), '60');
  assert.equal(req.headers.get('Urgency'), 'high');
  assert.equal(req.headers.get('Content-Encoding'), 'aes128gcm');
  assert.equal(req.headers.get('Content-Type'), 'application/octet-stream');
  assert.match(req.headers.get('Authorization'), /^vapid t=[\w-]+\.[\w-]+\.[\w-]+, k=[\w-]+$/);
  const body = new Uint8Array(await req.arrayBuffer());
  assert.deepEqual(JSON.parse(await decrypt(body)), { title: 'Rest over', body: 'Bench Press, set 2 of 3 · 60 kg × 8' });
});

test('vapidKeys makes a new pair that signs and verifies', async () => {
  const pair = await vapidKeys();
  assert.deepEqual(Object.keys(pair), ['VAPID_PUBLIC_KEY', 'VAPID_PRIVATE_KEY']);
  assert.equal(fromB64u(pair.VAPID_PUBLIC_KEY).length, 65);
  assert.equal(fromB64u(pair.VAPID_PRIVATE_KEY).length, 32);
  assert.notEqual((await vapidKeys()).VAPID_PRIVATE_KEY, pair.VAPID_PRIVATE_KEY);
  const header = await vapid(subscription.endpoint, { publicKey: pair.VAPID_PUBLIC_KEY, privateKey: pair.VAPID_PRIVATE_KEY, subject: keys.subject });
  const [, jwt] = header.match(/^vapid t=(\S+),/);
  const [h, c, sig] = jwt.split('.');
  const pub = await crypto.subtle.importKey('raw', fromB64u(pair.VAPID_PUBLIC_KEY), { name: 'ECDSA', namedCurve: 'P-256' }, false, ['verify']);
  assert.ok(await crypto.subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, pub, fromB64u(sig), new TextEncoder().encode(`${h}.${c}`)));
});
