// Helps a phone visitor put the app on their home screen (install.rs). Loaded
// before the app, since Chrome can offer its install dialog while it starts.
(() => {
  let offer = null;
  let installed = false;
  const changed = () => window.dispatchEvent(new Event('gt-install'));

  window.addEventListener('beforeinstallprompt', (ev) => {
    // The guide's own button opens the dialog instead of Chrome's banner.
    ev.preventDefault();
    offer = ev;
    changed();
  });
  window.addEventListener('appinstalled', () => {
    offer = null;
    installed = true;
    changed();
  });

  const standalone = () =>
    navigator.standalone === true ||
    ['standalone', 'fullscreen', 'minimal-ui'].some((m) => matchMedia(`(display-mode: ${m})`).matches);

  // Apps with a browser of their own, which mostly can't add to the home screen.
  const IN_APP = /FBAN|FBAV|FB_IAB|Instagram|Threads|Barcelona|TikTok|musical_ly|BytedanceWebview|Snapchat|Twitter|LinkedInApp|Pinterest|Line\/|MicroMessenger|GSA\//i;

  /** Which steps suit this browser, or '' on a computer and in the installed app. */
  function kind() {
    if (standalone()) return '';
    const ua = navigator.userAgent;
    // An iPad says it is a Mac; only its touch screen gives it away.
    if (/iPhone|iPad|iPod/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)) {
      // An in-app browser leaves out the "Safari/" every full browser has.
      if (IN_APP.test(ua) || !/Safari\//.test(ua)) return 'ios-in-app';
      if (/CriOS/.test(ua)) return 'ios-chrome';
      if (/FxiOS|EdgiOS|OPT\/|OPiOS|DuckDuckGo|YaBrowser/.test(ua)) return 'ios-other';
      // From Safari 26, Share is behind the ••• button on an iPhone. The
      // iPhone's system version in `ua` is frozen at 18, so ask Safari's.
      const safari = Number(ua.match(/Version\/(\d+)/)?.[1] ?? 0);
      return safari >= 26 && /iPhone/.test(ua) ? 'ios-safari-26' : 'ios-safari';
    }
    if (/Android/.test(ua)) {
      if (IN_APP.test(ua) || /; wv\)/.test(ua)) return 'android-in-app';
      if (/SamsungBrowser/.test(ua)) return 'android-samsung';
      if (/Firefox/.test(ua)) return 'android-firefox';
      return 'android';
    }
    return '';
  }

  /** The app's address, without anything a shared link added to it. */
  const link = () => location.origin + location.pathname;

  window.gtInstall = {
    kind,
    link,

    /** 'ready' while Chrome would show its dialog, 'installed' after it has, else ''. */
    state: () => (installed ? 'installed' : offer ? 'ready' : ''),

    /** From a tap: shows Chrome's dialog. An offer can be used only once. */
    async prompt() {
      const ev = offer;
      offer = null;
      try {
        await ev?.prompt();
      } catch {
        // Already used or withdrawn: the steps are still there.
      }
      changed();
    },

    /** From a tap: whether the link was copied. */
    async copy() {
      try {
        await navigator.clipboard.writeText(link());
        return true;
      } catch {
        return false;
      }
    },
  };
})();
