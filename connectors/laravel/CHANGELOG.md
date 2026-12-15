# Changelog

The PHP connector for Wident Polaris. Its version is the Polaris server's: a connector works with
the Polaris of the same minor version. The format follows
[Keep a Changelog](https://keepachangelog.com), and the versions follow
[Semantic Versioning](https://semver.org).

## [Unreleased]

## [0.2.2] - 2026-12-15

No change to the connector: it keeps its version in step with Polaris.

## [0.2.1] - 2026-12-15

No change to the connector: it keeps its version in step with Polaris.

## [0.2.0] - 2026-12-15

No change to the connector: it keeps its version in step with Polaris, which from 0.2.0 runs each
application's workers as the user that owns its folder.

## [0.1.1] - 2026-12-15

No change to the connector: the release fixes Polaris's own migrations on MySQL.

## [0.1.0] - 2026-12-14

### Added

- `polaris:deployed` registers the application with Polaris, or updates it, and restarts its
  workers; `polaris:leave` takes it off.
- Reports every job attempt to Polaris: name, queue, duration, outcome, error and tags. Tags come
  from a job's `tags()` method, or else from the Eloquent models it holds, as Horizon reads them.
- `polaris:probe` and `polaris:sync`, which Polaris runs for the queue sizes, the failed jobs and
  the batches.
- Holds the attempts in memory while Polaris cannot be reached, up to `POLARIS_BUFFER_LIMIT`, and
  never fails a job because Polaris is down.

[Unreleased]: https://github.com/widentonline/wident-polaris-laravel/compare/v0.2.2...HEAD
[0.2.2]: https://github.com/widentonline/wident-polaris-laravel/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/widentonline/wident-polaris-laravel/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/widentonline/wident-polaris-laravel/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/widentonline/wident-polaris-laravel/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/widentonline/wident-polaris-laravel/releases/tag/v0.1.0
