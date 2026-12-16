# Wident Polaris

One queue supervisor and dashboard for every Laravel application on a server, whether it runs on **Laravel Rust** or on **PHP**.

<p align="center">
  <a href="https://webdirect.dev"><img src="docs/logos/webdirect.png" alt="WebDirect" height="72"></a>
  &nbsp;&nbsp;
  <a href="https://teninvent.ro"><img src="docs/logos/teninvent.png" alt="TEN INVENT" height="72"></a>
</p>

<p align="center">
  Created by <a href="https://webdirect.dev">WebDirect</a> and <a href="https://teninvent.ro">TEN INVENT</a>.<br>
  Contact <a href="mailto:office@webdirect.dev">office@webdirect.dev</a>
  · <a href="mailto:office@teninvent.ro">office@teninvent.ro</a>
</p>

Polaris takes the place of a Horizon installed in every application. It runs each application's
queue workers, restarts them when they crash or when the application is deployed, adds workers
while jobs wait, replaces a worker that holds too much memory, and records every job attempt, so
one dashboard shows and searches the queues of all of them.

Each application keeps its own workers, database and queues. It installs only a small connector,
which registers it with Polaris on each deploy, reports its job attempts, and answers Polaris's
questions about its queues. It needs no Polaris tables, no dashboard route and no user of its own,
and **nothing on the server is edited when an application is added.**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/applications-dark.webp">
  <img src="docs/screenshots/applications-light.webp" alt="The Applications tab: every application on the server with its language, folder, health, workers, waiting jobs and errors" width="100%">
</picture>

## Stack

| Part        | What it is                                                                    |
| ----------- | ----------------------------------------------------------------------------- |
| Core        | `crates/wident-polaris`: Laravel Rust 0.3, its own database, one binary       |
| Dashboard   | `apps/desktop`: React 19 + Vite, embedded in the core and served on login     |
| Desktop app | `apps/desktop`: the same dashboard in Tauri 2, for several Polaris servers    |
| Rust apps   | `crates/wident-polaris-connector`: a crate the application adds               |
| PHP apps    | `connectors/laravel`: `wident/polaris-connector`, Laravel 11 or later         |
| Protocol    | `crates/wident-polaris-api`: the JSON both sides share, exported to TypeScript |

```
                 ┌───────────────── Polaris (one per server) ─────────────────┐
browser ──login──▶  web dashboard + /api        supervisor        database     │
desktop ──token──▶                                │  ▲                          │
                 └────────────────────────────────┼──┼──────────────────────────┘
                                 starts, stops,   │  │ deploys, job attempts
                                 runs commands    ▼  │ (signed with Polaris's key)
                     shop (Rust): app queue:work      blog (PHP): php artisan queue:work
```

## How an application joins

An application keeps a `polaris.toml` in its repository, the way a PHP application keeps
`config/horizon.php`, and its deploy script ends with `polaris:deployed`. That command sends
Polaris the application's name, its folder, how to run its commands, and the file. The first
deploy adds the application; every later one updates it and restarts its workers on the new code.
Polaris keeps what it was sent in its own database, so after a restart of its own it knows every
application again and starts their workers without waiting for a deploy.

That is the reason for the design. With Horizon, the shape of the worker pool lived in each
application but the dashboard, its login and its tables did too. With a supervisor configured on
the box, the dashboard lived in one place but the worker pool was a file somebody edited over SSH.
Here the pool is a file in the application's repository, reviewed and deployed with its code, and
the server is set up once.

## An application's `polaris.toml`

At the root of the application, next to its `.env`. Without one, the application gets one worker
on its default queue. Every setting, with its default, is in
[`polaris.example.toml`](polaris.example.toml).

```toml
[[workers]]
name = "mail"
queues = ["mail"]
processes = 1
max_processes = 4        # more while the oldest job waits past scale_after_wait
scale_after_wait = 30    # seconds
memory = 512             # megabytes

[[workers]]
name = "default"
queues = ["high", "default"]
concurrency = 8          # Rust only: jobs each process runs at once
```

| Setting            | Default                        | What it does                                                         |
| ------------------ | ------------------------------ | -------------------------------------------------------------------- |
| `queues`           | the connection's own queue     | read in this order of priority                                       |
| `connection`       | the application's default      | the queue connection the pool reads                                  |
| `processes`        | 1                              | always running                                                       |
| `max_processes`    | `processes`                    | at most, while jobs wait; back down after two idle minutes           |
| `scale_after_wait` | 30                             | seconds the oldest job waits before another process starts           |
| `scale_by`         | `"wait"`                       | `"size"`: grow while more than `scale_after_jobs` wait per job slot  |
| `scale_after_jobs` | 4                              | with `scale_by = "size"`, jobs waiting per job the processes run     |
| `balance`          | none                           | `"simple"` or `"auto"`: processes of their own for each queue        |
| `concurrency`      | 1                              | Rust: jobs one process runs at once. PHP refuses more than 1         |
| `memory`           | none (PHP: `queue:work`'s own) | megabytes; past it, the worker finishes its jobs and is replaced     |
| `max_jobs`         | none                           | the worker is replaced after this many jobs                          |
| `max_time`         | none                           | ... or after this many seconds                                       |
| `stop_timeout`     | 300                            | seconds a stopping worker gets to finish its jobs before `SIGKILL`   |
| `sleep`            | `queue:work`'s own (3)         | seconds an idle worker waits before asking for a job again           |
| `nice`             | none                           | 0 to 19: the processes yield the CPU to the web requests             |
| `timeout`, `tries` | none                           | PHP only, as `queue:work` takes them; a Rust job sets its own        |
| `rest`, `backoff`  | none                           | PHP only: seconds between jobs; seconds before a retry (`[1, 5, 10]`) |
| `force`            | false                          | PHP only: work while the application is down for maintenance         |

**Balancing, as Horizon's `balance`.** Without it, every process of a pool works its queues in
priority order. `balance = "simple"` splits `max_processes` evenly over the queues, fixed.
`balance = "auto"` gives each queue `processes` of its own and lets each grow while its jobs wait,
out of one budget of `max_processes` for the whole pool: a busy queue takes what a quiet one
leaves.

These apply to the whole application, as Horizon's `waits`, `trim`, `silenced` and `environments`
did:

```toml
silenced = ["App\\Jobs\\Heartbeat"]   # their runs that succeed stay out of the Jobs list
silenced_tags = ["noisy"]             # ... and those of jobs carrying one of these tags

[waits]                  # seconds the oldest job may wait before the application needs a look
"redis:mail" = 60        # by connection:queue, or by bare queue name
default = 600

[keep]                   # seconds Polaris keeps the application's job runs
completed = 3600         # the ones that succeeded
failed = 604800          # the ones that failed or were retried

[environments.production.workers.mail]
max_processes = 8        # what changes for the `mail` worker when APP_ENV is `production`
```

| Setting          | Default              | What it does                                                               |
| ---------------- | -------------------- | -------------------------------------------------------------------------- |
| `waits`          | 300 for every queue  | past it, the application shows "needs a look" naming the queue             |
| `keep.completed` | `POLARIS_KEEP_HOURS` | how long a run that succeeded stays searchable                             |
| `keep.failed`    | `POLARIS_KEEP_HOURS` | how long a failed or retried run stays                                     |
| `silenced`       | none                 | jobs, by name, whose successes the list leaves out; failures still show    |
| `silenced_tags`  | none                 | the same, for jobs carrying one of these tags                              |
| `environments`   | none                 | per `APP_ENV`: a key replaces the file's, `workers.<name>` changes one pool |

The connector sends the application's `APP_ENV` with each deploy, so the same file serves every
server it is deployed to.

**A PHP worker runs one job at a time.** `concurrency` above 1 is refused at deploy rather than
quietly ignored, with a message to raise `processes` instead. A Laravel Rust worker is one process
running many jobs, which is why the same pool needs far fewer processes there.

## How Polaris runs the workers

- **Starting.** For each pool, Polaris starts `queue:work` in the application's folder, as the
  user that owns the folder: the application's binary for Rust, `php artisan` with the PHP that
  ran `polaris:deployed` for PHP. The workers get the application's own `.env`, plus
  `POLARIS_URL`, `POLARIS_APP` and `POLARIS_KEY` from Polaris, and nothing else from Polaris's
  environment.
- **Crashing.** A worker that exits on its own is started again. One that crashed waits first, 2,
  4, 8 seconds and so on up to a minute, so a broken release does not spin a CPU.
- **Deploying.** On `polaris:deployed`, Polaris sends `SIGTERM` to that application's workers.
  They finish the jobs in hand, take no new one, and exit; fresh ones start on the new code and
  settings. Past `stop_timeout` the old ones are killed. Other applications are not touched. For
  Rust, a changed binary triggers the same restart even without the command, so old code never
  stays in memory.
- **Scaling.** A pool grows one process at a time up to `max_processes` while its oldest job has
  waited longer than `scale_after_wait` (or, with `scale_by = "size"`, while more jobs wait than
  its processes take in `scale_after_jobs` rounds), and gives processes back after two idle
  minutes. A queue balanced `auto` grows only into what its sibling queues leave of the pool's
  `max_processes`.
- **Memory.** Polaris reads each worker's resident memory. Past `memory`, the worker is stopped
  the same graceful way and a fresh one takes its place.
- **Stopping.** On `SIGTERM` or Ctrl+C, Polaris stops every worker of every application the same
  way before it exits, so a restart of Polaris loses no job either.

**Pause and resume act on the application's own queues.** Retry, forget, pause, resume, clearing a
queue and retrying a batch run the framework's `queue:*` commands in the application, so they go
through its database, its Redis and its cache. Clearing a PHP queue passes `--force`, which
`queue:clear` asks for in production; the dashboard asks for a second click instead. Polaris knows the difference between the two frameworks: a paused PHP queue is resumed
with `queue:resume`, a Rust one with `queue:continue`. Pausing needs a cache store the workers
share, such as `database` or `redis`; with `array` or `memory` the command succeeds and no worker
ever hears of it.

## Installing the connector

The application's `.env` is the same on every application of a server, but for the name:

```dotenv
POLARIS_URL=http://10.0.0.5:8090
POLARIS_KEY=the key Polaris's .env holds
POLARIS_APP=shop                 # APP_NAME as a slug when unset
```

`POLARIS_ENABLED=false` turns the connector off, and `POLARIS_BUFFER_LIMIT` (5000) caps how many
attempts it holds in memory while Polaris cannot be reached. A connector never fails a job because
Polaris is down: it keeps the attempts and sends them once Polaris answers.

### Laravel Rust

```toml
# Cargo.toml
wident-polaris-connector = { git = "https://github.com/widentonline/wident-polaris-rs", tag = "v0.2.2" }
```

```rust
// src/app.rs
.with_providers(|providers| {
    providers.add(wident_polaris_connector::ConnectorServiceProvider);
})
```

A job tags the attempt it runs, so the dashboard finds every job about one order:

```rust
async fn handle(self, attempt: &laravel::queue::Attempt) -> laravel::Result<()> {
    wident_polaris_connector::tag(attempt, [format!("Order:{}", self.order_id)]);
    // ...
}
```

### Laravel on PHP

A PHP job is tagged as Horizon tags it: by its own `tags()` method, or else by the Eloquent models
it holds, as `App\Models\Order:42`. The tags travel in the job's payload, so the worker reports
them without loading anything.

Composer installs the package from
[wident-polaris-laravel](https://github.com/widentonline/wident-polaris-laravel), a read-only copy
of `connectors/laravel`, pushed there with each release
(`git subtree split --prefix=connectors/laravel`, tagged with the same version). Composer reads a package only at the root of a repository,
which is the whole reason that copy exists. **Work on the connector here, never there**: a commit
made in the copy is overwritten by the next push.

```json
"repositories": [
    { "type": "vcs", "url": "https://github.com/widentonline/wident-polaris-laravel" }
]
```

```bash
composer require wident/polaris-connector:^0.2
```

The package registers itself.

## Deployment

The connector's whole part in a deploy is one line, at the very end, after migrations: Polaris
restarts the workers the moment it hears from it, and a worker started before `migrate` would run
the new code against the old schema.

**Laravel Rust:**

The binary comes built (in CI, or on a workstation into a deploy branch); building a release on the
production server takes memory away from the sites on it.

```bash
cd $FORGE_SITE_PATH

./app migrate --force

# Registers the application on its first deploy, updates it on every later one,
# and restarts its workers on the new binary and the new polaris.toml.
# A refusal (a folder outside POLARIS_ALLOWED_DIRS, a bad polaris.toml, a wrong
# key) exits non-zero, so the deploy is reported as failed rather than looking
# finished while the old workers go on running.
./app polaris:deployed
```

**PHP**, where it takes the place of `horizon:terminate`:

```bash
cd $FORGE_SITE_PATH

$FORGE_COMPOSER install --no-dev --no-interaction --prefer-dist --optimize-autoloader

$FORGE_PHP artisan optimize
$FORGE_PHP artisan migrate --force

$FORGE_PHP artisan polaris:deployed
```

Leave the line bare: `2>/dev/null || true` after it hides a refusal, and the old workers go on
running the old code while the deploy reports success.

On Forge's zero-downtime deploys the script runs in the new release before `current` is switched.
Polaris records the folder the command ran in, so the workers start in that release and the
next deploy moves them. Turn off Forge's _Restarting Laravel Horizon workers_ phase and remove the
Horizon daemon: Polaris owns the workers now, and two supervisors over one queue run every job
twice as often as anyone planned.

`polaris:leave`, or **Remove from Polaris** on the application's dashboard, takes an application
off: its workers finish their jobs and stop. The next `polaris:deployed` brings it back.

## Installing Polaris on a server

One Polaris per server runs the queues of every application on it. Each
[release](https://github.com/widentonline/wident-polaris-rs/releases) carries it built for Linux,
`arm64` and `x86_64` (glibc 2.34 or newer: Debian 12, Ubuntu 22.04 and later), as one file with
the dashboard inside: the server needs no Rust, no Node and no build tools. Every step below runs
as root, once.

### 1. Its own user

Polaris runs as a user of its own, `polaris`, which is no site's and never root, and starts each
application's workers as the user that owns the application's folder, as Forge runs a site's
Horizon as the site's user. One `sudo` rule allows it for every user but root, so a site added
later needs nothing on the server:

```bash
useradd --system --user-group --create-home --home-dir /home/polaris --shell /usr/sbin/nologin polaris
cat > /etc/sudoers.d/polaris <<'SUDO'
Defaults:polaris !syslog, !use_pty, !pam_session
polaris ALL=(ALL, !root) NOPASSWD:SETENV: ALL
SUDO
chmod 440 /etc/sudoers.d/polaris && visudo -cf /etc/sudoers.d/polaris
```

Polaris goes further than the rule: it runs an application only as a user from `POLARIS_MIN_UID`
(1000) up, so never as root nor a system user such as `mysql` or `www-data`, and it has to be able
to read the application's folder, as Forge's site folders are. An application whose folder belongs
to `polaris` itself runs directly, without `sudo`. `POLARIS_KEY` reaches the workers through
`sudo --preserve-env`, never their command line, which every user on the server can read.

### 2. The binary

```bash
V=v0.2.2; A=$(uname -m | sed 's/aarch64/arm64/')
cd /tmp
curl -fsSLO https://github.com/widentonline/wident-polaris-rs/releases/download/$V/wident-polaris-$V-linux-$A.tar.gz
curl -fsSLO https://github.com/widentonline/wident-polaris-rs/releases/download/$V/SHA256SUMS
sha256sum -c --ignore-missing SHA256SUMS
tar -xzf wident-polaris-$V-linux-$A.tar.gz
install -d -o polaris -g polaris -m 750 /home/polaris/app
install -o polaris -g polaris -m 755 wident-polaris-$V-linux-$A/wident-polaris /home/polaris/app/
```

### 3. Its settings

`10.0.0.5` stands for the server's private address: the dashboard and the applications reach
Polaris there, and it is never exposed publicly.

```bash
cat > /home/polaris/app/.env <<ENV
APP_ENV=production
APP_URL=http://10.0.0.5:8090
DATABASE_URL=sqlite:///home/polaris/app/polaris.sqlite?mode=rwc
POLARIS_KEY=$(openssl rand -hex 32)
POLARIS_ALLOWED_DIRS=/home
SERVER_SHUTDOWN_TIMEOUT=320
ENV
chown polaris:polaris /home/polaris/app/.env && chmod 600 /home/polaris/app/.env
```

SQLite needs nothing else. For MySQL or PostgreSQL, create a database and a user of its own for
Polaris and set `DATABASE_URL=mysql://polaris:password@host:3306/polaris` (or `postgres://...`);
the release carries all three drivers. The password is part of a URL, so a character such as
`@ : / # ? %` in it is percent-encoded. [Every setting](#every-setting) is listed below.

### 4. Its database and first user

```bash
cd /home/polaris/app
sudo -u polaris ./wident-polaris key:generate                  # fills APP_KEY
sudo -u polaris ./wident-polaris migrate --force
sudo -u polaris ./wident-polaris user:create you@example.com   # prints the password once
sudo -u polaris ./wident-polaris token:create laptop           # optional, for the desktop app; printed once
```

### 5. Running it

```bash
cat > /etc/systemd/system/wident-polaris.service <<'UNIT'
[Unit]
Description=Wident Polaris
Wants=network-online.target
After=network-online.target
StartLimitIntervalSec=0

[Service]
User=polaris
Group=polaris
WorkingDirectory=/home/polaris/app
ExecStart=/home/polaris/app/wident-polaris serve --host=10.0.0.5 --port=8090
KillSignal=SIGTERM
KillMode=mixed
TimeoutStopSec=330
Restart=always
RestartSec=5

[Install]
WantedBy=multi-user.target
UNIT
systemctl daemon-reload && systemctl enable --now wident-polaris && systemctl status wident-polaris --no-pager
```

`--host` is the private address of step 3. The stop signal goes to Polaris alone
(`KillMode=mixed`), which gives its workers `SERVER_SHUTDOWN_TIMEOUT` seconds to finish their jobs
before stopping the rest; systemd's own wait has to be longer still, or it kills Polaris first. So:
each pool's `stop_timeout` (300 by default) < `SERVER_SHUTDOWN_TIMEOUT` (320) < `TimeoutStopSec`
(330). A Forge daemon is not the place for it: Forge runs daemons as `forge` or a site's user, and
Polaris has to run as `polaris`.

### 6. Signing in, and the applications

Open `http://10.0.0.5:8090` and sign in with the user of step 4. Then each application gets the
connector ([Installing the connector](#installing-the-connector)), with `POLARIS_URL` set to
`APP_URL` and the same `POLARIS_KEY` as Polaris's `.env`, a `polaris.toml`, and
`polaris:deployed` at the end of its deploy ([Deployment](#deployment)). Its first deploy
registers it, and its workers show on the dashboard.

`sudo -u polaris ./wident-polaris polaris:apps`, in `/home/polaris/app`, lists the applications
registered and what is wrong with any of them.

### Updating

```bash
cd /home/polaris/app
sudo -u polaris ./wident-polaris update            # shows the newest release's notes and asks before changing anything
sudo -u polaris ./wident-polaris update --check    # only shows them
sudo -u polaris ./wident-polaris update --version=v0.2.2
```

It shows the release notes and their link on GitHub, warns when the release is a new minor
version (which may change `polaris.toml` or what the connectors send), lists what it will do, and
asks; the answer is no unless you say yes. Then it downloads the build for the server, checks it
against `SHA256SUMS`, puts it in place keeping the old binary as `wident-polaris.old`, runs the
migrations (putting the old binary back if they fail), and stops `serve`, whose workers finish the
jobs they are on; systemd (`Restart=always`) starts it again on the new binary. `--force` skips the question, for scripts.

### Every setting

Polaris reads a `.env` in its folder like any Laravel Rust application:

```dotenv
APP_KEY=base64:...
APP_URL=http://10.0.0.5:8090
DATABASE_URL=mysql://polaris:secret@10.0.1.2:3306/polaris   # mysql, postgres or sqlite: the release carries all three

POLARIS_KEY=                       # at least 32 characters: openssl rand -hex 32
POLARIS_ALLOWED_DIRS=/home         # where applications may run from; Polaris's home when empty
POLARIS_MIN_UID=1000               # the lowest user an application may run as; never root
POLARIS_CONNECT_URL=               # where applications reach Polaris; APP_URL when empty
POLARIS_KEEP_HOURS=168             # how long job attempts and queue snapshots are kept
POLARIS_PROBE_SECONDS=5            # how often queue sizes are asked for
POLARIS_SUPERVISE=true             # false: only show what the applications report
SERVER_SHUTDOWN_TIMEOUT=320        # seconds the workers get to finish when Polaris stops (20 if unset)

POLARIS_NOTIFY_MAIL=ops@example.com          # who gets told when an application needs a look
POLARIS_NOTIFY_SLACK=https://hooks.slack.com/services/...   # a Slack incoming webhook, too
POLARIS_NOTIFY_REPEAT_MINUTES=60   # how often a problem that lasts is told again

MAIL_MAILER=smtp                   # smtp, resend or ses; the MAIL_* of a Laravel app
MAIL_HOST=smtp.example.com
MAIL_PORT=587
MAIL_ENCRYPTION=tls
MAIL_USERNAME=
MAIL_PASSWORD=
MAIL_FROM_ADDRESS=polaris@example.com
```

**Notifications, as Horizon's `routeMailNotificationsTo` and `routeSlackNotificationsTo`.** Polaris
checks every minute and tells of a job waiting past its `waits`, an application that stops
answering, no worker running, or workers that keep exiting. A problem is told once it lasts two
checks in a row, so a deploy's restart stays quiet; again every `POLARIS_NOTIFY_REPEAT_MINUTES`
while it lasts; and once more when it is gone. Errors in the last hour show on the dashboard only.

### Building it yourself

```bash
git clone --branch v0.2.2 https://github.com/widentonline/wident-polaris-rs && cd wident-polaris-rs
cd apps/desktop && npm ci && npm run build && cd ../..
cargo build --release -p wident-polaris
```

The dashboard is embedded in the binary at build time, which is why it is built first.

### What keeps it safe

`POLARIS_KEY` lets an application ask Polaris to run a program, and every site holds it, so
Polaris trusts a registration only as far as the server's own files back it.

- **Folders.** A registration naming a folder outside `POLARIS_ALLOWED_DIRS` is refused, and so is
  a Rust binary outside it. A PHP registration must name a `php` binary. Paths are compared after
  resolving symlinks, so `../` and a link out of the folder do not get through.
- **Each site's own code.** A site runs as the user that owns its folder, and only with what
  that user owns: its own Rust binary, or the server's PHP (a root-owned binary) with its own
  `artisan`, and the `polaris.toml` in its folder, read as that user, which must be the one the
  deploy sent. So a site that leaks the key cannot have another site's user run its code, a
  binary of its own or an `LD_PRELOAD` in a made-up `polaris.toml`: each is refused.
- **The user.** Polaris refuses to run as root, and runs no application as root or as a system
  user. Its own web server holds no more than the `polaris` user's rights.
- **The address.** Bind it to an internal address. The dashboard has its own users, kept in
  Polaris's database with hashed passwords, none of them tied to any application's `users` table.
  A signed-in browser may change something only from the dashboard's own pages
  (`Sec-Fetch-Site: same-origin`), whatever its cookie settings.
- **The secrets.** The connector key is compared in constant time; desktop tokens are stored only
  as hashes.

## The dashboard

Open Polaris's address in a browser and sign in. The dashboard follows the system's light or dark
mode; each picture here shows the one GitHub is set to.

### Applications

Every application on the server, Rust and PHP side by side: its folder, health and why, workers running out of those it should have, waiting jobs and how long the oldest has waited, attempts, errors and failed jobs in the last hour, and when it last deployed.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/applications-dark.webp">
  <img src="docs/screenshots/applications-light.webp" alt="The Applications tab" width="100%">
</picture>

### Dashboard

One application: its attempts, errors, failed jobs and run time, attempts per minute, its workers with their memory, crashes and the last lines each wrote, and its queues. **Restart workers** and **Remove from Polaris** act on it alone.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/dashboard-dark.webp">
  <img src="docs/screenshots/dashboard-light.webp" alt="An application's dashboard" width="100%">
</picture>

### Queues

Every queue of the application with its pending, delayed and reserved jobs, how long the oldest has waited, its attempts, errors and average run. Picking one shows its history over time, and pauses, resumes or clears it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/queues-dark.webp">
  <img src="docs/screenshots/queues-light.webp" alt="The Queues tab" width="100%">
</picture>

### Jobs

Every attempt, searchable by job name, job ID, tag or error text, and filtered by application, outcome, queue and time range. A tag under a job finds every job carrying it; silenced jobs show only when asked for.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/jobs-dark.webp">
  <img src="docs/screenshots/jobs-light.webp" alt="The Jobs tab" width="100%">
</picture>

### Failed jobs

The jobs that ran out of tries, read from each application's own `failed_jobs`, with retry and forget one by one or **Retry all**.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/failed-dark.webp">
  <img src="docs/screenshots/failed-light.webp" alt="The Failed jobs tab" width="100%">
</picture>

### Metrics

Every job with its attempts, error rate, average and longest run, to find the slow ones and the ones that keep failing.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/metrics-dark.webp">
  <img src="docs/screenshots/metrics-light.webp" alt="The Metrics tab" width="100%">
</picture>

### Batches

Job batches with their progress and failures. A batch with failed jobs has a button that retries them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/batches-dark.webp">
  <img src="docs/screenshots/batches-light.webp" alt="The Batches tab" width="100%">
</picture>

The desktop app shows several Polaris servers, such as production and staging. In **Servers**,
add Polaris's address with a token from `token:create`; the token stays in the system keychain
and never reaches the page.

```bash
cd apps/desktop
npm run dev             # the dashboard in a browser, against POLARIS_PREVIEW_URL (127.0.0.1:8090)
npm run tauri dev       # the desktop app
```

## Trying it

The Rust connector's example is a small application with three kinds of jobs. Two copies in two
folders are two applications:

```bash
cargo build -p wident-polaris -p wident-polaris-connector --example playground
mkdir -p try/polaris try/shop try/blog
cp target/debug/examples/playground try/shop/app
cp target/debug/examples/playground try/blog/app
(cd try/shop && ./app migrate --force) && (cd try/blog && ./app migrate --force)
```

Write `try/polaris/.env` with `APP_KEY`, `APP_URL=http://127.0.0.1:8090`, a SQLite
`DATABASE_URL`, a `POLARIS_KEY` and `POLARIS_ALLOWED_DIRS` set to the `try` folder's full path.
In `try/polaris`, run the commands under **Running Polaris**. Then register each application and
queue work:

```bash
cd try/shop
POLARIS_URL=http://127.0.0.1:8090 POLARIS_KEY=... POLARIS_APP=shop ./app polaris:deployed
./app playground:dispatch 200
```

## Quality checks

```bash
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all --check
cargo test -p wident-polaris-api --features ts      # rewrites the TypeScript types
cd apps/desktop && npx tsc --noEmit
cd connectors/laravel && composer install && vendor/bin/phpunit
```

## Security

A security problem does not go in an issue. Write to
[security@wident.online](mailto:security@wident.online), or use the form at
[wident.online/security](https://wident.online/security#reporting). The key and
the policy are at
[wident.online/.well-known/security.txt](https://wident.online/.well-known/security.txt).
A reply comes within 72 hours, and the advisory is published once a patch
exists.

## Versioning

Polaris follows [Semantic Versioning](https://semver.org). A release is a `vX.Y.Z` tag on this
repository; the same tag lands on wident-polaris-laravel, so the core and both connectors share one
version and a connector works with the Polaris of the same minor version. Until 1.0, a minor
release may change `polaris.toml` or the connector protocol: [CHANGELOG.md](CHANGELOG.md) says
what to change when it does.

## Status

v0.2.2, in use on our own servers. The core, both connectors and the dashboard are implemented and tested end to end with Rust and PHP applications, on SQLite and MySQL. Each release carries Linux binaries; not published to crates.io or Packagist.

## License

MIT.
