// Motion on anime.js (vendor/anime.min.js). Rust calls these through `fx.rs`.
// Every function does nothing, or finishes at once, when anime.js failed to
// load or the phone asks for reduced motion, so the UI never waits on one.
(() => {
  const still = () => !window.anime || matchMedia('(prefers-reduced-motion: reduce)').matches;

  window.gtMotion = {
    /** A bottom sheet rises into place with a small spring. */
    sheetIn(el) {
      if (still()) return;
      anime.animate(el, {
        translateY: ['100%', '0%'],
        ease: anime.spring({ bounce: 0.12, duration: 360 }),
      });
    },

    /** The Tag's number rolls up into place when it changes. It never fades,
     *  so it stays readable even if the animation is cut short. */
    roll(el) {
      if (still()) return;
      anime.animate(el, {
        translateY: ['28%', '0%'],
        ease: anime.spring({ bounce: 0.2, duration: 320 }),
      });
    },

    /** The sheet drops out of view, then `done` runs (it closes the dialog). */
    sheetOut(el, done) {
      if (still()) {
        done();
        return;
      }
      anime.animate(el, {
        translateY: '100%',
        duration: 180,
        ease: 'inQuad',
        onComplete: () => done(),
      });
    },
  };
})();
