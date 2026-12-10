# wident-horizon-rs

One Horizon for every Laravel Rust application on a server. It runs each application's queue
workers, restarts them when they crash or when the application is deployed, adds workers while
jobs wait, and records every job attempt, so one dashboard shows and searches the queues of all
of them.

Each application keeps its own workers, database and queues. It installs only a small connector,
which reports its job attempts to Horizon and answers Horizon's questions about its queues. It
needs no Horizon tables, no dashboard route and no user of its own.

| Crate or folder | What it is |
| --- | --- |
| `crates/wident-horizon` | The Horizon server: supervisor, API, web dashboard, its own database. |
| `crates/wident-horizon-connector` | The package an application installs. |
| `crates/wident-horizon-api` | The JSON types both sides share, exported to TypeScript. |
| `apps/desktop` | The dashboard: React, served by Horizon in a browser, and a Tauri desktop app. |

## How it works

```
                 ┌───────────────── Horizon (one per server) ─────────────────┐
browser ──login──▶  web dashboard + /api        supervisor        database     │
desktop ──token──▶                                │  ▲                          │
                 └────────────────────────────────┼──┼──────────────────────────┘
                                 starts, stops,   │  │ job attempts, deploys
                                 runs commands    ▼  │ (signed with the app's token)
                         shop: queue:work ×N  + connector      blog: queue:work + connector
```

- **Workers.** For each application, Horizon starts `<binary> queue:work` in the application's
  folder, one process per pool, with the pool's queues and concurrency. A worker that exits is
  started again, after a backoff when it crashed. A pool grows to `max_processes` while its
  oldest job waits longer than `scale_after_wait`, and shrinks after two idle minutes.
- **Deploys.** The deploy script ends with `./app horizon:deployed`. Horizon then sends `SIGTERM`
  to that application's workers, which finish the jobs in hand and take no new one, and starts
  fresh ones on the new binary; past `stop_timeout` it kills them. Other applications' workers
  are left alone. A changed binary triggers the same restart even without the command, so old
  code never stays in memory.
- **Data.** The connector sends each job attempt to Horizon every 2 seconds, and on its way out.
  Horizon asks each application for its queue sizes and paused queues every 5 seconds
  (`horizon:probe`) and copies its failed jobs and batches every minute (`horizon:sync`).
- **Actions.** Retry, forget, pause and continue run the framework's `queue:*` commands with the
  application's binary, so they act on its own database and queues.
- **Stopping.** On `SIGTERM` or Ctrl+C, Horizon stops every worker the same graceful way before
  it exits.

## Installing the connector in an application

```toml
# Cargo.toml
wident-horizon-connector = { git = "https://github.com/widentonline/wident-horizon-rs" }
```

```rust
// src/app.rs
.with_providers(|providers| {
    providers.add(wident_horizon_connector::ConnectorServiceProvider);
})
```

Horizon gives the workers it starts everything the connector needs. Only the deploy command
runs outside Horizon, so the application's `.env` also holds:

```env
HORIZON_URL=http://10.0.0.5:8090
HORIZON_APP=shop
HORIZON_APP_TOKEN=the token horizon.toml gives the shop
```

Then in the deploy script, after the new release is in place:

```sh
./app horizon:deployed
```

`HORIZON_ENABLED=false` turns the connector off, and `HORIZON_BUFFER_LIMIT` (5000) caps how many
attempts it holds while Horizon cannot be reached.

## Running Horizon

```sh
cargo build --release -p wident-horizon
```

The binary holds the web dashboard; build `apps/desktop` first (`npm ci && npm run build`) to
embed the current one. In its folder, Horizon reads a `.env` like any Laravel Rust application:

```env
APP_KEY=base64:...
APP_URL=http://10.0.0.5:8090
DATABASE_URL=postgres://horizon@localhost/horizon
HORIZON_APPS=horizon.toml        # the applications, see horizon.example.toml
HORIZON_CONNECT_URL=             # where applications reach Horizon, APP_URL when empty
HORIZON_KEEP_HOURS=168           # how long job attempts and queue snapshots are kept
HORIZON_PROBE_SECONDS=5
HORIZON_SUPERVISE=true           # false: only show what the applications report
```

```sh
wident-horizon migrate --force
wident-horizon horizon:apps                   # checks horizon.toml and every binary
wident-horizon user:create you@example.com    # prints a password for the web dashboard
wident-horizon token:create laptop            # prints a token for the desktop app
wident-horizon serve --host=10.0.0.5 --port=8090
```

Bind it to an internal address. As a systemd service:

```ini
[Unit]
Description=Wident Horizon
After=network.target

[Service]
WorkingDirectory=/srv/horizon
ExecStart=/srv/horizon/wident-horizon serve --host=10.0.0.5 --port=8090
KillSignal=SIGTERM
TimeoutStopSec=330
Restart=always
User=deploy

[Install]
WantedBy=multi-user.target
```

`TimeoutStopSec` should exceed the longest `stop_timeout`, so systemd does not kill workers that
are still finishing their jobs. Horizon runs as the user the applications deploy as.

## The dashboard

Open Horizon's address in a browser and sign in. **Applications** shows every application with
its health, workers, waiting jobs, errors and failed jobs. Picking one shows its dashboard, its
workers with the last lines each wrote, and its queues. Jobs, Failed jobs, Metrics and Batches
search across all applications or one.

The desktop app shows several Horizons, for instance production and staging. In **Servers**, add
Horizon's address with a token from `token:create`; the token stays in the system keychain.

```sh
cd apps/desktop
npm run dev             # the dashboard in a browser, against HORIZON_PREVIEW_URL (127.0.0.1:8090)
npm run tauri dev       # the desktop app
```

## Trying it

The connector's example is a small application with three kinds of jobs. Two copies in two
folders are two applications:

```sh
cargo build -p wident-horizon -p wident-horizon-connector --example playground
mkdir -p try/horizon try/shop try/blog
cp target/debug/examples/playground try/shop/app
cp target/debug/examples/playground try/blog/app
(cd try/shop && ./app migrate --force) && (cd try/blog && ./app migrate --force)
```

Write `try/horizon/horizon.toml` with `shop` and `blog` (`dir = "../shop"`, `binary = "app"`, a
token of 16 characters or more each), and `try/horizon/.env` with `APP_KEY`,
`APP_URL=http://127.0.0.1:8090` and a SQLite `DATABASE_URL`. Then in `try/horizon` run the
commands under "Running Horizon", and queue work with `./app playground:dispatch 200` in an
application's folder.

## Tests

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo test -p wident-horizon-api --features ts   # writes the TypeScript types
cd apps/desktop && npx tsc --noEmit
```
