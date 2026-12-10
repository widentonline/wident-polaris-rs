# wident-horizon-rs

A queue dashboard for [Laravel Rust](https://crates.io/crates/laravel-rust) applications, in two
parts:

- **`wident-horizon`**, a package the application installs. It records every job attempt the
  worker reports, takes a snapshot of each queue's sizes every minute, and serves both as a JSON
  API behind a bearer token.
- **Wident Horizon**, a desktop app (Tauri, React, Rust) that reads that API on one or more
  servers: throughput, queues and their history, a searchable list of runs, failed jobs with
  retry and forget, metrics per job, and batches.

`wident-horizon-api` holds the API's JSON as Rust types, shared by both, and exports their
TypeScript twins for the app.

## Installing the package

```toml
[dependencies]
wident-horizon = { git = "https://github.com/widentonline/wident-horizon-rs" }
```

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(wident_horizon::HorizonServiceProvider);
    })
```

Then run the migrations. They add `horizon_job_runs` and `horizon_queue_snapshots`. The
framework's own `failed_jobs` and `job_batches` tables are read as they are.

The provider registers two scheduled tasks: `horizon:snapshot` every minute and `horizon:prune`
every hour. Both need the scheduler running (`schedule:work`, or `schedule:run` from cron).

| Variable | Default | What it does |
|---|---|---|
| `HORIZON_TOKEN` | none | The API's bearer token. Without one, the API answers 404. |
| `HORIZON_ENABLED` | `true` | `false` stops recording and hides the API. |
| `HORIZON_PATH` | `horizon/api` | Where the API answers. |
| `HORIZON_QUEUES` | empty | Queues to watch besides the default connection's default queue, as `connection:queue,…`. A queue that ran a job in the last day is watched anyway. |
| `HORIZON_KEEP_HOURS` | `168` | How long runs and snapshots are kept. |
| `HORIZON_LOAD_MIGRATIONS` | `true` | `false` when the application publishes the migrations itself. |

Use a long random token, and serve the API over HTTPS. Pausing a queue only reaches the workers
when the cache store is shared with them (`database` or `redis`, not `memory`).

## The API

Every route sits under `HORIZON_PATH` and needs `Authorization: Bearer <HORIZON_TOKEN>`.

| Route | What it answers |
|---|---|
| `GET /overview` | The last hour in numbers, attempts per minute, and every watched queue |
| `GET /queues?search=` | Watched queues with their sizes and last hour |
| `GET /queues/{connection}/{queue}/history?hours=` | The queue's snapshots |
| `POST /queues/{connection}/{queue}/pause`, `/continue` | Pauses or resumes the queue |
| `GET /jobs?search=&outcome=&connection=&queue=&hours=&per_page=&page=` | Attempts, newest first. `search` matches the job's name, its ID or its error. `outcome=errors` keeps the retried and failed ones. |
| `GET /jobs/metrics?hours=&search=` | Attempts, errors and run times per job |
| `GET /jobs/{job_id}` | Every attempt of one job, and its failed row |
| `GET /failed?search=&connection=&queue=` | Failed jobs, newest first |
| `GET /failed/{id}` | One failed job with its error and payload |
| `POST /failed/{id}/retry`, `POST /failed/retry`, `DELETE /failed/{id}` | Retry one, retry all, forget one |
| `GET /batches?search=` | Batches, newest first |

Retrying, forgetting and pausing run the framework's own `queue:retry`, `queue:forget`,
`queue:pause` and `queue:continue` commands with the application's binary.

What the worker does not report, the dashboard cannot show: the error of an attempt that was
retried (only the last attempt's is kept), and the payloads of jobs still waiting on Redis.

## The desktop app

```sh
cd apps/desktop
npm install
npm run tauri dev     # the app, with hot reload
npm run tauri build   # an installer for this platform
```

Add a server with its API address, such as `https://example.com/horizon/api`, and its token. The
token is kept in the system keychain; the server list in the app's configuration folder. Calls
go out from the app's Rust side, so the token never reaches the page and the server needs no
CORS rules.

`npm run dev` on its own serves the screens to a browser tab too, reading one server through
Vite's proxy: `HORIZON_PREVIEW_URL` and `HORIZON_PREVIEW_TOKEN` name it, the playground below by
default.

After changing the API's types, regenerate the TypeScript ones:

```sh
cargo test -p wident-horizon-api --features ts
```

## Trying it with the playground

`crates/wident-horizon/examples/playground.rs` is a small application with the package and three
kinds of demo jobs, kept in `target/playground.sqlite`, with the token `playground`:

```sh
cargo run -p wident-horizon --example playground -- migrate
cargo run -p wident-horizon --example playground -- serve --port=8010
cargo run -p wident-horizon --example playground -- queue:work --queue=default,mail,images
cargo run -p wident-horizon --example playground -- schedule:work
cargo run -p wident-horizon --example playground -- playground:dispatch 200
```

## Tests

```sh
cargo test -p wident-horizon                     # SQLite in memory
HORIZON_TEST_DATABASE_URL=mysql://… cargo test -p wident-horizon -- --test-threads=1
cd apps/desktop/src-tauri && cargo test
cd apps/desktop && npm run typecheck
```
