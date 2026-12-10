# wident/polaris-connector

Connects a Laravel application on PHP to a [Wident Polaris](../../README.md) server. Polaris runs
the application's queue workers, restarts them on deploy, and shows its jobs next to every other
application of the server, Rust or PHP.

```sh
composer require wident/polaris-connector
```

```env
POLARIS_URL=http://10.0.0.5:8090
POLARIS_KEY=the key Polaris's .env holds
POLARIS_APP=shop                 # APP_NAME as a slug when unset
```

Describe the workers in `polaris.toml` at the application's root (see `polaris.example.toml` at the
repository's root), and end the deploy script with:

```sh
php artisan polaris:deployed
```

| Command | What it does |
| --- | --- |
| `polaris:deployed` | Registers the application with Polaris, which restarts its workers on the new code. |
| `polaris:leave` | Takes the application off Polaris; the next deploy brings it back. |
| `polaris:probe` | Prints the queues' sizes and paused state as JSON, for Polaris. |
| `polaris:sync` | Prints the failed jobs and recent batches as JSON, for Polaris. |

`php artisan vendor:publish --tag=polaris-config` copies `config/polaris.php` into the application.

```sh
composer install && vendor/bin/phpunit
```
