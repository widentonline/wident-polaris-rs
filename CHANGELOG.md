# Changelog

Every release of Wident Polaris: the server, the Rust connector, the PHP connector and the desktop
app share one version. The format follows [Keep a Changelog](https://keepachangelog.com), and the
versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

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

[Unreleased]: https://github.com/widentonline/wident-polaris-rs/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/widentonline/wident-polaris-rs/releases/tag/v0.1.0
