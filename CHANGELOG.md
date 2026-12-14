# Changelog

Every release of Wident Polaris: the server, the Rust connector, the PHP connector and the desktop
app share one version. The format follows [Keep a Changelog](https://keepachangelog.com), and the
versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

## [0.1.1] - 2026-12-15

### Fixed

- **`migrate` on MySQL.** The last migration of 0.1.0 stopped on MySQL, which refuses a column
  comment with a backslash; SQLite and PostgreSQL accept it, so no test saw it. The comment no
  longer has one, and a test checks every migration for it. Nothing to do on SQLite or PostgreSQL:
  the migration already ran there, and only the comment's text changed.
- **Workers stopped after 20 seconds.** When Polaris stops it waits `SERVER_SHUTDOWN_TIMEOUT` for
  its workers, 20 seconds unless set, whatever the pools' `stop_timeout` and the daemon's stop
  wait. The README now sets it to 320 and says how the three fit together: set it in Polaris's
  `.env` too.

### Added

- **`wident-polaris update`.** Shows the new release's notes and link, warns when it is a new minor
  version, lists what it will do and asks, no by default. Then it downloads the build for the
  server, checks it against `SHA256SUMS`, swaps it in keeping `wident-polaris.old`, runs the
  migrations (putting the old binary back if they fail) and restarts `serve`. `--check` only
  shows; `--version` picks a release; `--force` skips the question. Updating to 0.1.1 itself is
  still by hand: 0.1.0 has no `update`.
- **Linux binaries on every release**, `arm64` and `x86_64`, with `SHA256SUMS`: Polaris installs
  without Rust, Node or build tools on the server.

## [0.1.0] - 2026-12-14

The first release: one Polaris per server supervises the queue workers of every Laravel
application on it, Rust and PHP alike, in place of a Horizon installed in each.

### Added

- **Supervisor.** Starts each application's workers, restarts them when they crash, stops them
  gracefully on deploy and when Polaris stops, and restarts any that cross their `memory` limit
  or `max_time`.
- **Registration on deploy.** `polaris:deployed` registers the application or updates it and
  restarts only its workers. `polaris:leave` takes it off. The server keeps no list of
  applications, and runs binaries only from `POLARIS_ALLOWED_DIRS`.
- **`polaris.toml` in each application**, the counterpart of `config/horizon.php`: worker pools
  with `queues`, `concurrency`, `processes` and `max_processes`, scaling by wait or by size,
  `balance = "simple"` or `"auto"`, `sleep`, `nice`, PHP's `rest`, `backoff` and `force`,
  per-queue `[waits]`, `[keep]` for history, `silenced` jobs and tags, and per-environment
  overrides.
- **Dashboard**, served by Polaris on its internal address with its own users: applications and
  their workers, queues, job runs with search by name, ID, error and tag, failed jobs, batches and
  metrics. Retry, forget, pause, continue, clear a queue and retry a batch.
- **Notifications** by mail and Slack when an application needs a look (it stops answering, no
  worker runs, workers keep exiting, a queue waits past its limit, jobs failed in the last hour)
  and again when it is back to normal.
- **Rust connector** (`wident-polaris-connector`) and **PHP connector**
  (`wident/polaris-connector`, Laravel 11 to 13): report every job attempt with its tags, the
  queue sizes and the failed jobs, and add the `polaris:*` commands.
- **Desktop app** for macOS, Windows and Linux, which reads several Polaris servers with tokens kept
  in the system keychain.

[Unreleased]: https://github.com/widentonline/wident-polaris-rs/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/widentonline/wident-polaris-rs/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/widentonline/wident-polaris-rs/releases/tag/v0.1.0
