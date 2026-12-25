# Working on Vibes

## Issue or pull request?

- **Open a small PR directly** for a focused bug fix, regression test or documentation correction. Include reproduction steps and evidence.
- **Open an issue first** for a new feature, UI or shortcut change, provider interface, dependency, permission, storage change or large refactor. Agree on scope with the owner, then link the issue from each small PR. A previously agreed issue covers follow-up work within scope.
- Report sensitive issues privately to the owner. Never include account data, raw logs, credentials or private links.

Branch from current `main`. Keep unrelated edits separate. A draft PR is welcome for early feedback. Ask @petolofsson to review the final diff and leave merging to the owner. Re-request review after changes. See [provider development](docs/provider-development.md) and [GitHub checks and owner review](docs/github.md).

## Local workflow

Read [AGENTS.md](AGENTS.md) and [BRIEF.md](BRIEF.md) in full. Read the [current handoff](handoff.md). Check Git status, [progress and approvals](ROADMAP.md) and the affected decision records. Preserve existing changes and stable brief section IDs. Use public documentation for workflow research only. Do not import reference code, assets, branding or history.

Work within the approved phase. Record the decision, changed files, commands, observed results, limitations, open risks and next task. At every boundary give the owner a short summary and wait for approval before starting the next phase. External publication needs separate permission.

For interface changes, start with the [UI design principles for Ratatui](docs/design-principles.md).

For Linux changes, check both desktop and minimal builds. Use the [documentation index](docs/README.md) to find the guides affected by a change. Keep the Markdown brief and portable snapshot synchronized. Leave generated review exports in the ignored `output/` directory and put approved design references in `docs/previews/`. Run `python3 -B tools/check_review.py` with cached Cargo dependencies and tmux. It installs inside a temporary directory, tests keyboard navigation and removes its own installation. The [Phase 6 procedure](docs/phase-6.md#repeat-the-checks) also covers the manual browser link and optional Docker checks.

Before sensitive work read [SECURITY.md](SECURITY.md). Use deterministic fixtures and synthetic secrets. Run the [full verification matrix](BRIEF.md#verification), inspect rendered screens, record performance and fix regressions. Run `cargo test --locked` for a quick offline workflow check with cached dependencies. The synthetic OAuth tests need temporary IPv4 loopback access. After a release build, run `python3 -B tools/check_login.py` for a fake Google redirect and denial. It must use an isolated home and stop before contacting Google. Review [the screen snapshots](tests/snapshots) before accepting changes. The [Linux PTY harness](tools/baseline.py) requires a release build, Python 3.11+ and procfs. It writes `target/baseline.json` by default. Choose a new `--output` path to retain a comparison. With the same release build, run `python3 -B tools/check_input.py` for the [terminal input checks](tools/check_input.py). Document unavailable checks and native test gaps explicitly. Keep credentials, account data and private logs out of changes and handoffs.

For Linux playback checks, build the release binary and run `python3 -B tools/check_playback.py`. It generates WAV files, uses null output and signals only the processes launched for the test. Optional `--formats` uses system FFmpeg for synthetic signals. Optional `--measure target/audio.json` records CPU and memory. Only `--device` opens the native audio output with a silent WAV. The [acceptance plan](docs/acceptance.md) distinguishes local results from release gates.
