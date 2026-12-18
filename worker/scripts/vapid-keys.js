// Prints a new VAPID key pair as JSON, for `npx wrangler secret bulk`.
// Pipe it straight in, so the private key is never shown or saved:
//   node scripts/vapid-keys.js | npx wrangler secret bulk
import { vapidKeys } from '../src/push.js';

console.log(JSON.stringify(await vapidKeys()));
