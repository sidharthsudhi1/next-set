// Rest alerts and the Android workout panel. Both are notifications shown
// through the service worker (see sw.js): rest alerts come as a push from
// the coach server, the panel straight from the app. iPhones offer push only
// to the app opened from the Home Screen, and ask permission only after a tap.
(() => {
  // One workout notification at a time: each new one replaces the last.
  const TAG = 'workout';
  const bytes = (b64u) => Uint8Array.from(atob(b64u.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));
  const same = (buf, want) => !!buf && buf.byteLength === want.length && new Uint8Array(buf).every((b, i) => b === want[i]);

  /** 'unsupported', 'default', 'granted' or 'denied'. */
  function permission() {
    if (!('serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window)) return 'unsupported';
    return Notification.permission;
  }

  /** This phone's subscription for `key`, made (again) if missing or for an older key. */
  async function subscribe(key) {
    const reg = await navigator.serviceWorker.ready;
    let sub = await reg.pushManager.getSubscription();
    if (!key) return sub ? JSON.stringify(sub) : '';
    const want = bytes(key);
    if (sub && !same(sub.options?.applicationServerKey, want)) {
      await sub.unsubscribe();
      sub = null;
    }
    if (!sub) sub = await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: want });
    return JSON.stringify(sub);
  }

  window.gtPush = {
    android: () => /Android/i.test(navigator.userAgent),

    permission,

    /** From a tap: asks permission, then subscribes. The subscription as JSON, or '' when refused. */
    async enable(key) {
      if ((await Notification.requestPermission()) !== 'granted') return '';
      return subscribe(key);
    },

    /** The subscription to send an alert to, or '' when permission is gone. */
    async subscription(key) {
      if (permission() !== 'granted') return '';
      return subscribe(key);
    },

    async disable() {
      const reg = await navigator.serviceWorker.ready;
      const sub = await reg.pushManager.getSubscription();
      if (sub) await sub.unsubscribe();
      for (const n of await reg.getNotifications({ tag: TAG })) n.close();
    },

    /** Shows or quietly updates the workout notification. */
    async panel(title, body) {
      if (permission() !== 'granted') return;
      const reg = await navigator.serviceWorker.ready;
      const icon = new URL('icons/icon-192.png', document.baseURI).href;
      await reg.showNotification(title, { body, tag: TAG, silent: true, renotify: false, icon });
    },

    async clear() {
      if (permission() !== 'granted') return;
      const reg = await navigator.serviceWorker.ready;
      for (const n of await reg.getNotifications({ tag: TAG })) n.close();
    },
  };
})();
