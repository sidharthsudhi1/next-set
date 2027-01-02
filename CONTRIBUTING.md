# Contributing to Zero-One

Thanks for helping. This is a personal project, so replies can be slow and not every idea will fit.

## Before you start

- **Small fix** (a bug, a typo, a clearer sentence): open a pull request.
- **New feature, new training rule or change to stored data:** open an issue first and wait for a yes. It saves you writing code that can't be merged.
- **Security problem:** don't post the details in public. Open an issue that only asks for a private way to report it.

Read [ARCHITECTURE.md](ARCHITECTURE.md) before you change code. Its rules are the ones reviews hold to.

## Set up

Fork and clone the repository, then follow [Build and run](README.md#build-and-run) in the README. You need Rust with the WebAssembly target, and Trunk. The Worker and browser tests also need Node.js, and the browser tests need Python 3.

You don't need the AI coach or any account to work on the app. The browser tests use a fake coach.

## Development rules

1. **One topic per pull request.** Every changed line should trace back to it. Leave nearby code, comments and formatting alone.
2. **Write the test first.** A bug fix starts with a test that fails because of the bug. A new rule starts with a test of what it should do.
3. **Keep it simple.** Write the least code that solves the problem. Don't add settings, abstractions or dependencies nobody asked for.
4. **Match the code around you**, even if you would write it differently.
5. **Cite your source.** A training rule needs published research, added to the README's [rules table](README.md#the-rules-it-follows). Reviews and meta-analyses count for more than single studies, and studies for more than opinion.
6. **Keep the coach in step.** If you change a rule the coach explains, update `RULES` in `engine/src/coach.rs` too.
7. **Make it usable by everyone.** Screens meet WCAG 2.1 AA, respect reduced motion, and work one-handed on a phone 320 px wide.
8. **Write plainly.** Use short sentences and British spelling in the app and the docs. This is general training guidance, so never present it as medical advice.

## Check your work

Run these from the top of the repository before you open a pull request. Run `rustup update stable` first, because the checks on GitHub use the newest stable Rust:

```sh
cargo fmt --check
cargo clippy -p engine --all-targets -- -D warnings
cargo clippy -p gym-trainer --target wasm32-unknown-unknown -- -D warnings
cargo test -p engine --release
```

If you changed `worker/`:

```sh
cd worker && npm test
```

If you changed anything the app shows or does, run the browser tests. Pull requests don't run them for you:

```sh
cd e2e && npm install && npx playwright install chromium webkit
npm run build && npm test
```

If a contract test says a file in `contract/agent/` is out of date and you meant to change it, write the files again and read the diff before you commit it:

```sh
UPDATE_CONTRACT=1 cargo test -p engine --test contract
```

### Coach changes

Changes to the coach's prompts, tools or checks also need an [eval run](README.md#the-coach-agent) against the real model. That takes your own Worker and costs a few cents. If you can't run it, say so in the pull request and the maintainer will.

## Open a pull request

- Branch from `main`, with a name such as `feat/pounds` or `fix/rest-timer`.
- Start commit messages with the kind of change: `feat:`, `fix:`, `docs:` or `test:`.
- Fill in the template. Add before and after screenshots for anything visible.
- Say what you didn't test. That is more useful than a tick that isn't true.

Merging to `main` publishes the live site straight away, so the checks must pass first. The Worker is deployed by hand.

By contributing, you agree that your work is shared under the project's [MIT licence](LICENSE).
