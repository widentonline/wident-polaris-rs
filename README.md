# wident-polaris-rs

One Polaris for every Laravel Rust application on a server. It runs each application's queue
workers, restarts them when they crash or when the application is deployed, adds workers while
jobs wait, and records every job attempt, so one dashboard shows and searches the queues of all
of them.

Each application keeps its own workers, database and queues. It installs only a small connector,
which reports its job attempts to Polaris and answers Polaris's questions about its queues. It
needs no Polaris tables, no dashboard route and no user of its own.

| Crate or folder | What it is |
| --- | --- |
| `crates/wident-polaris` | The Polaris server: supervisor, API, web dashboard, its own database. |
| `crates/wident-polaris-connector` | The package an application installs. |
| `crates/wident-polaris-api` | The JSON types both sides share, exported to TypeScript. |
| `apps/desktop` | The dashboard: React, served by Polaris in a browser, and a Tauri desktop app. |

## How it works

```
                 ┌───────────────── Polaris (one per server) ─────────────────┐
browser ──login──▶  web dashboard + /api        supervisor        database     │
desktop ──token──▶                                │  ▲                          │
                 └────────────────────────────────┼──┼──────────────────────────┘
                                 starts, stops,   │  │ job attempts, deploys
                                 runs commands    ▼  │ (signed with the app's token)
                         shop: queue:work ×N  + connector      blog: queue:work + connector
```

- **Workers.** For each application, Polaris starts `<binary> queue:work` in the application's
  folder, one process per pool, with the pool's queues and concurrency. A worker that exits is
  started again, after a backoff when it crashed. A pool grows to `max_processes` while its
  oldest job waits longer than `scale_after_wait`, and shrinks after two idle minutes.
- **Deploys.** The deploy script ends with `./app polaris:deployed`. Polaris then sends `SIGTERM`
  to that application's workers, which finish the jobs in hand and take no new one, and starts
  fresh ones on the new binary; past `stop_timeout` it kills them. Other applications' workers
  are left alone. A changed binary triggers the same restart even without the command, so old
  code never stays in memory.
- **Data.** The connector sends each job attempt to Polaris every 2 seconds, and on its way out.
  Polaris asks each application for its queue sizes and paused queues every 5 seconds
  (`polaris:probe`) and copies its failed jobs and batches every minute (`polaris:sync`).
- **Actions.** Retry, forget, pause and continue run the framework's `queue:*` commands with the
  application's binary, so they act on its own database and queues.
- **Stopping.** On `SIGTERM` or Ctrl+C, Polaris stops every worker the same graceful way before
  it exits.

## Installing the connector in an application

```toml
# Cargo.toml
wident-polaris-connector = { git = "https://github.com/widentonline/wident-polaris-rs" }
```

```rust
// src/app.rs
.with_providers(|providers| {
    providers.add(wident_polaris_connector::ConnectorServiceProvider);
})
```

Polaris gives the workers it starts everything the connector needs. Only the deploy command
runs outside Polaris, so the application's `.env` also holds:

```env
POLARIS_URL=http://10.0.0.5:8090
POLARIS_APP=shop
POLARIS_APP_TOKEN=the token polaris.toml gives the shop
```

Then in the deploy script, after the new release is in place:

```sh
./app polaris:deployed
```

`POLARIS_ENABLED=false` turns the connector off, and `POLARIS_BUFFER_LIMIT` (5000) caps how many
attempts it holds while Polaris cannot be reached.

## Running Polaris

```sh
cargo build --release -p wident-polaris
```

The binary holds the web dashboard; build `apps/desktop` first (`npm ci && npm run build`) to
embed the current one. In its folder, Polaris reads a `.env` like any Laravel Rust application:

```env
APP_KEY=base64:...
APP_URL=http://10.0.0.5:8090
DATABASE_URL=postgres://polaris@localhost/polaris
POLARIS_APPS=polaris.toml        # the applications, see polaris.example.toml
POLARIS_CONNECT_URL=             # where applications reach Polaris, APP_URL when empty
POLARIS_KEEP_HOURS=168           # how long job attempts and queue snapshots are kept
POLARIS_PROBE_SECONDS=5
POLARIS_SUPERVISE=true           # false: only show what the applications report
```

```sh
wident-polaris migrate --force
wident-polaris polaris:apps                   # checks polaris.toml and every binary
wident-polaris user:create you@example.com    # prints a password for the web dashboard
wident-polaris token:create laptop            # prints a token for the desktop app
wident-polaris serve --host=10.0.0.5 --port=8090
```

Bind it to an internal address. As a systemd service:

```ini
[Unit]
Description=Wident Polaris
After=network.target

[Service]
WorkingDirectory=/srv/polaris
ExecStart=/srv/polaris/wident-polaris serve --host=10.0.0.5 --port=8090
KillSignal=SIGTERM
TimeoutStopSec=330
Restart=always
User=deploy

[Install]
WantedBy=multi-user.target
```

`TimeoutStopSec` should exceed the longest `stop_timeout`, so systemd does not kill workers that
are still finishing their jobs. Polaris runs as the user the applications deploy as.

## The dashboard

Open Polaris's address in a browser and sign in. **Applications** shows every application with
its health, workers, waiting jobs, errors and failed jobs. Picking one shows its dashboard, its
workers with the last lines each wrote, and its queues. Jobs, Failed jobs, Metrics and Batches
search across all applications or one.

The desktop app shows several Polaris servers, such as production and staging. In **Servers**, add
Polaris's address with a token from `token:create`; the token stays in the system keychain.

```sh
cd apps/desktop
npm run dev             # the dashboard in a browser, against POLARIS_PREVIEW_URL (127.0.0.1:8090)
npm run tauri dev       # the desktop app
```

## Trying it

The connector's example is a small application with three kinds of jobs. Two copies in two
folders are two applications:

```sh
cargo build -p wident-polaris -p wident-polaris-connector --example playground
mkdir -p try/polaris try/shop try/blog
cp target/debug/examples/playground try/shop/app
cp target/debug/examples/playground try/blog/app
(cd try/shop && ./app migrate --force) && (cd try/blog && ./app migrate --force)
```

Write `try/polaris/polaris.toml` with `shop` and `blog` (`dir = "../shop"`, `binary = "app"`, a
token of 16 characters or more each), and `try/polaris/.env` with `APP_KEY`,
`APP_URL=http://127.0.0.1:8090` and a SQLite `DATABASE_URL`. Then in `try/polaris` run the
commands under "Running Polaris", and queue work with `./app playground:dispatch 200` in an
application's folder.

## Tests

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo test -p wident-polaris-api --features ts   # writes the TypeScript types
cd apps/desktop && npx tsc --noEmit
```
