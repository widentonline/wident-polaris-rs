# wident-polaris-rs

One Polaris for every Laravel application on a server, written in Rust or in PHP. It runs each
application's queue workers, restarts them when they crash or when the application is deployed,
adds workers while jobs wait, replaces workers that hold too much memory, and records every job
attempt, so one dashboard shows and searches the queues of all of them.

Each application keeps its own workers, database and queues. It installs only a small connector,
which registers it with Polaris on each deploy, reports its job attempts, and answers Polaris's
questions about its queues. It needs no Polaris tables, no dashboard route and no user of its own,
and nothing on the server is edited when an application is added.

| Crate or folder | What it is |
| --- | --- |
| `crates/wident-polaris` | The Polaris server: supervisor, API, web dashboard, its own database. |
| `crates/wident-polaris-connector` | The connector a Laravel Rust application installs. |
| `connectors/laravel` | The connector a Laravel PHP application installs: `wident/polaris-connector`. |
| `crates/wident-polaris-api` | The JSON both sides share, exported to TypeScript. |
| `apps/desktop` | The dashboard: React, served by Polaris in a browser, and a Tauri desktop app. |

## How it works

```
                 ┌───────────────── Polaris (one per server) ─────────────────┐
browser ──login──▶  web dashboard + /api        supervisor        database     │
desktop ──token──▶                                │  ▲                          │
                 └────────────────────────────────┼──┼──────────────────────────┘
                                 starts, stops,   │  │ deploys, job attempts
                                 runs commands    ▼  │ (signed with Polaris's key)
                     shop (Rust): app queue:work      blog (PHP): php artisan queue:work
```

- **Joining.** Each application keeps a `polaris.toml` in its repository, as a PHP application
  keeps `config/horizon.php`. Its deploy script ends with `polaris:deployed`, which sends Polaris
  the application's name, its folder, how to run its commands, and that file. The first deploy
  adds the application; every later one updates it. Polaris keeps it in its own database, so it
  knows every application again after a restart.
- **Workers.** For each pool in `polaris.toml`, Polaris starts `queue:work` in the application's
  folder: the application's binary for Rust, `php artisan` for PHP. A worker that exits is started
  again, after a backoff when it crashed. A pool grows to `max_processes` while its oldest job
  waits longer than `scale_after_wait`, and shrinks after two idle minutes. A worker past its
  `memory` finishes its jobs and a fresh one takes its place.
- **Deploys.** On `polaris:deployed`, Polaris sends `SIGTERM` to that application's workers, which
  finish the jobs in hand and take no new one, and starts fresh ones on the new code and settings;
  past `stop_timeout` it kills them. Other applications' workers are left alone. For Rust, a
  changed binary triggers the same restart even without the command, so old code never stays in
  memory.
- **Data.** The connector sends each job attempt to Polaris every 2 seconds, and as the worker
  stops. Polaris asks each application for its queue sizes and paused queues every 5 seconds
  (`polaris:probe`) and copies its failed jobs and batches every minute (`polaris:sync`).
- **Actions.** Retry, forget, pause and continue run the framework's own `queue:*` commands in the
  application, so they act on its database and queues.
- **Leaving.** **Remove from Polaris** on an application's dashboard, or `polaris:leave`, stops its
  workers once their jobs are done. Its next deploy brings it back.
- **Stopping.** On `SIGTERM` or Ctrl+C, Polaris stops every worker the same graceful way before
  it exits.

## An application's `polaris.toml`

At the root of the application, next to its `.env`. Without one, the application gets one worker
on its default queue. `polaris.example.toml` lists every setting.

```toml
[[workers]]
name = "mail"
queues = ["mail"]
processes = 1
max_processes = 4        # more while the oldest job waits past scale_after_wait seconds
scale_after_wait = 30
memory = 512             # megabytes

[[workers]]
name = "default"
queues = ["high", "default"]
concurrency = 8          # Rust: jobs each process runs at once
```

A PHP worker runs one job at a time, so a PHP pool grows with `processes` and `max_processes`,
and takes `timeout` and `tries` as `queue:work` does. A Laravel Rust job sets its own `timeout` and
`tries`.

## Installing the connector

The application's `.env`, the same on every application of a server but for the name:

```env
POLARIS_URL=http://10.0.0.5:8090
POLARIS_KEY=the key Polaris's .env holds
POLARIS_APP=shop                 # APP_NAME as a slug when unset
```

`POLARIS_ENABLED=false` turns the connector off, and `POLARIS_BUFFER_LIMIT` (5000) caps how many
attempts it holds while Polaris cannot be reached.

### Laravel Rust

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

At the end of the deploy script, from the application's folder:

```sh
./app polaris:deployed
```

### Laravel on PHP

Laravel 11 or later. The package registers itself:

```sh
composer require wident/polaris-connector
```

The package lives in `connectors/laravel` of this repository, and Composer reads a Git repository
only from its root. Until it has a repository of its own, point Composer at a checkout:

```json
"repositories": [
    { "type": "path", "url": "../wident-polaris-rs/connectors/laravel" }
]
```

At the end of the deploy script, in place of `php artisan horizon:terminate`:

```sh
php artisan polaris:deployed
```

Polaris runs `php artisan queue:work` with the PHP binary that ran `polaris:deployed`. Pausing a
queue needs a cache store the workers share, such as `database` or `redis`.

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
POLARIS_KEY=                     # at least 32 characters: openssl rand -hex 32
POLARIS_ALLOWED_DIRS=/home/forge # where applications may run from, Polaris's home when empty
POLARIS_CONNECT_URL=             # where applications reach Polaris, APP_URL when empty
POLARIS_KEEP_HOURS=168           # how long job attempts and queue snapshots are kept
POLARIS_PROBE_SECONDS=5
POLARIS_SUPERVISE=true           # false: only show what the applications report
```

`POLARIS_KEY` lets an application register a program for Polaris to run, so Polaris refuses any
folder outside `POLARIS_ALLOWED_DIRS`, and any Rust binary outside it. Run Polaris as the user the
applications deploy as, never as root, and bind it to an internal address.

```sh
wident-polaris migrate --force
wident-polaris user:create you@example.com    # prints a password for the web dashboard
wident-polaris token:create laptop            # prints a token for the desktop app
wident-polaris serve --host=10.0.0.5 --port=8090
wident-polaris polaris:apps                   # the applications registered, and what is wrong
```

As a systemd service:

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
User=forge

[Install]
WantedBy=multi-user.target
```

`TimeoutStopSec` should exceed the longest `stop_timeout`, so systemd does not kill workers that
are still finishing their jobs.

## The dashboard

Open Polaris's address in a browser and sign in. **Applications** shows every application with
its language, folder, health, workers, waiting jobs, errors and failed jobs. Picking one shows its
dashboard, its workers with their memory and the last lines each wrote, and its queues. Jobs,
Failed jobs, Metrics and Batches search across all applications or one.

The desktop app shows several Polaris servers, such as production and staging. In **Servers**, add
Polaris's address with a token from `token:create`; the token stays in the system keychain.

```sh
cd apps/desktop
npm run dev             # the dashboard in a browser, against POLARIS_PREVIEW_URL (127.0.0.1:8090)
npm run tauri dev       # the desktop app
```

## Trying it

The Rust connector's example is a small application with three kinds of jobs. Two copies in two
folders are two applications:

```sh
cargo build -p wident-polaris -p wident-polaris-connector --example playground
mkdir -p try/polaris try/shop try/blog
cp target/debug/examples/playground try/shop/app
cp target/debug/examples/playground try/blog/app
(cd try/shop && ./app migrate --force) && (cd try/blog && ./app migrate --force)
```

Write `try/polaris/.env` with `APP_KEY`, `APP_URL=http://127.0.0.1:8090`, a SQLite `DATABASE_URL`,
a `POLARIS_KEY` and `POLARIS_ALLOWED_DIRS` set to the `try` folder's full path. In `try/polaris`,
run the commands under "Running Polaris". Then register each application and queue work:

```sh
cd try/shop
POLARIS_URL=http://127.0.0.1:8090 POLARIS_KEY=... POLARIS_APP=shop ./app polaris:deployed
./app playground:dispatch 200
```

## Tests

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo test -p wident-polaris-api --features ts   # writes the TypeScript types
cd apps/desktop && npx tsc --noEmit
cd connectors/laravel && composer install && vendor/bin/phpunit
```
