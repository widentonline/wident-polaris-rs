# Wident Polaris for Laravel

Connects a Laravel application to a Wident Polaris server, which runs its queue workers and shows its jobs next to every other application on the server, PHP or Rust.

<p align="center">
  <a href="https://webdirect.dev"><img src="art/webdirect.png" alt="WebDirect" height="72"></a>
  &nbsp;&nbsp;
  <a href="https://teninvent.ro"><img src="art/teninvent.png" alt="TEN INVENT" height="72"></a>
</p>

<p align="center">
  Created by <a href="https://webdirect.dev">WebDirect</a> and <a href="https://teninvent.ro">TEN INVENT</a>.<br>
  Contact <a href="mailto:office@webdirect.dev">office@webdirect.dev</a>
  · <a href="mailto:office@teninvent.ro">office@teninvent.ro</a>
</p>

> **This repository is a read-only copy** of `connectors/laravel` in
> [wident-polaris-rs](https://github.com/widentonline/wident-polaris-rs), pushed there on every
> commit to `main` and every `v*` tag. Send changes, issues and pull requests to that repository:
> a commit made here is overwritten by the next push.

Polaris takes the place of a Horizon installed in every application. The application keeps its
own workers, database and queues; this package is all it installs. It registers the application
with Polaris on each deploy, sends Polaris every job attempt, and answers Polaris's questions
about its queues. It adds no tables, no dashboard route and no gate.

## Stack

| Part      | Version                                       |
| --------- | --------------------------------------------- |
| PHP       | 8.2 or later                                  |
| Laravel   | 11, 12 or 13                                  |
| Queues    | any driver: `database`, `redis`, `sqs`, ...   |
| Polaris   | the server in wident-polaris-rs               |

## Installing

```json
"repositories": [
    { "type": "vcs", "url": "https://github.com/widentonline/wident-polaris-laravel" }
]
```

```bash
composer require wident/polaris-connector:^0.2
```

The package registers itself. Its version follows the Polaris server's: `0.2.x` of the connector
works with Polaris `0.2.x`. What changed in each release is in [CHANGELOG.md](CHANGELOG.md).

Then the `.env`, the same on every application of a server but for the name:

```dotenv
POLARIS_URL=http://10.0.0.5:8090
POLARIS_KEY=the key Polaris's .env holds
POLARIS_APP=shop                 # APP_NAME as a slug when unset
```

`POLARIS_ENABLED=false` turns it off, and `POLARIS_BUFFER_LIMIT` (5000) caps how many attempts it
holds in memory while Polaris cannot be reached. A job never fails because Polaris is down: the
attempts wait and go out once Polaris answers.

## The workers: `polaris.toml`

What `config/horizon.php` was, at the root of the application, in its repository:

```toml
[[workers]]
name = "mail"
queues = ["mail"]
processes = 1
max_processes = 4        # more while the oldest job waits past scale_after_wait
scale_after_wait = 30    # seconds
memory = 512             # megabytes: past it, the worker is replaced once its job is done
timeout = 60
tries = 3

[[workers]]
name = "default"
queues = ["high", "default"]
balance = "auto"         # each queue its own processes, out of max_processes, as Horizon's balance
processes = 1
max_processes = 6
backoff = [1, 5, 10]     # rest, sleep, force and nice are there too
```

`silenced = ["App\\Jobs\\Heartbeat"]`, above the first `[[workers]]`, keeps a job's successes out
of the Jobs list, as Horizon's `silenced`.

Polaris runs each pool as `php artisan queue:work`, with the PHP binary that ran
`polaris:deployed`, in the application's folder. Without the file the application gets one worker
on its default queue. Every setting and its default is in
[`polaris.example.toml`](https://github.com/widentonline/wident-polaris-rs/blob/main/polaris.example.toml).

**A PHP worker runs one job at a time**, so a pool grows with `processes` and `max_processes`.
`concurrency` above 1 belongs to Laravel Rust and is refused at deploy rather than ignored.

## Deployment

One line, at the end of the deploy script, in place of `horizon:terminate`:

```bash
$FORGE_COMPOSER install --no-dev --no-interaction --prefer-dist --optimize-autoloader

$FORGE_PHP artisan optimize
$FORGE_PHP artisan migrate --force

# Registers the application on its first deploy, updates it on every later one,
# and restarts its workers on the new code and the new polaris.toml. A refusal
# exits non-zero, so the deploy is reported as failed rather than looking
# finished while the old workers go on running.
$FORGE_PHP artisan polaris:deployed
```

It goes after `migrate`: Polaris restarts the workers the moment it hears from it, and a worker
started before the migrations would run the new code against the old schema. Leave it bare:
`2>/dev/null || true` after it hides a refusal, and the old workers go on running the old code
while the deploy reports success. On Forge's zero-downtime deploys it runs in the new release,
before `$ACTIVATE_RELEASE()`.

### Moving off Horizon

Polaris owns the workers now, and two supervisors reading one queue is twice the workers anyone
planned for, so Horizon goes in the same deploy:

1. `polaris.toml` from `config/horizon.php`: one `[[workers]]` per supervisor, with its queues,
   `balance`, `processes`/`max_processes`, `memory`, `timeout` and `tries`, and `[waits]` from its
   `waits`.
2. `composer remove laravel/horizon`, then delete `config/horizon.php`,
   `app/Providers/HorizonServiceProvider.php` and its line in `bootstrap/providers.php`, and the
   `horizon:snapshot` entry in the schedule.
3. In the deploy script, `polaris:deployed` in place of `horizon:terminate`; turn off Forge's
   _Restarting Laravel Horizon workers_ phase.
4. In Forge, delete the Horizon daemon (`php artisan horizon`) once the deploy has gone out.

To take an application off later, as when a site is shut down, run `php artisan polaris:leave` in
it before deleting it: its workers finish their jobs and stop.

**Pausing needs a shared cache.** Polaris pauses a queue with `queue:pause` and resumes it with
`queue:resume`, both run in the application. The flag lives in the cache, so with the `array`
store the command succeeds and no worker ever hears of it; `database` or `redis` work.

## Commands

| Command            | What it does                                                                     |
| ------------------ | -------------------------------------------------------------------------------- |
| `polaris:deployed` | Registers the application with Polaris, which restarts its workers on new code. |
| `polaris:leave`    | Takes the application off Polaris; the next `polaris:deployed` brings it back.  |
| `polaris:probe`    | Prints the queues' sizes and paused state as JSON. Polaris runs it.             |
| `polaris:sync`     | Prints the failed jobs and recent batches as JSON. Polaris runs it.             |

`php artisan vendor:publish --tag=polaris-config` copies `config/polaris.php` into the
application, though every setting in it is read from the `.env`.

## What it sends

Each attempt of each job: its id, name, connection, queue, attempt number, outcome (succeeded,
released, retrying or failed), duration, its tags and, when it failed, the error. Not the payload.

**Tags, as Horizon's.** When a job is dispatched, the package reads its `tags()` method, or else the
Eloquent models it holds, as `App\Models\Order:42`, and puts them in the job's payload; the
worker sends them with each attempt. Polaris finds every job about one order from them. A queued
mailable, notification, broadcast event or listener is tagged by what it wraps. Failed
jobs stay in the application's own `failed_jobs` table; Polaris copies them, payload included,
with `polaris:sync` once a minute, so retry and forget act on the application's table and not on a
copy.

The attempts are sent every two seconds while the worker runs, and once more as it stops, signed
with `POLARIS_KEY` and named with `X-Polaris-App`.

## Tests

```bash
composer install && vendor/bin/phpunit
```

## Security

A security problem does not go in an issue. Write to
[security@wident.online](mailto:security@wident.online), or use the form at
[wident.online/security](https://wident.online/security#reporting). The key and
the policy are at
[wident.online/.well-known/security.txt](https://wident.online/.well-known/security.txt).
A reply comes within 72 hours, and the advisory is published once a patch
exists.

## Status

v0.2.2. Runs in production with the `redis` queue driver, and is tested with the `database` one, against a running Polaris. Not on Packagist yet.

## License

MIT.
