<?php

namespace Wident\Polaris\Console;

use Illuminate\Console\Command;
use Throwable;
use Wident\Polaris\Target;

/**
 * Registers the application with Polaris, which restarts its workers on the new code.
 */
final class DeployedCommand extends Command
{
    protected $signature = 'polaris:deployed';

    protected $description = 'Register the application with Polaris, which restarts its queue workers on the new code';

    protected $help = 'Run it last in the deploy script. The first run adds the application to Polaris; every run '
        .'sends its polaris.toml again. The old workers finish the jobs they hold before they stop.';

    public function handle(): int
    {
        $target = Target::current();
        if ($target === null) {
            $this->warn('Polaris is not configured: set POLARIS_URL and POLARIS_KEY.');

            return self::SUCCESS;
        }

        $file = base_path('polaris.toml');
        $registration = [
            'app' => $target->app,
            'runtime' => 'php',
            'dir' => base_path(),
            'command' => [PHP_BINARY, base_path('artisan')],
            'config' => is_file($file) ? (string) file_get_contents($file) : '',
            // Picks the `[environments.<name>]` overrides of polaris.toml, as Horizon's own.
            'environment' => (string) app()->environment(),
        ];

        try {
            $response = $target->request(30)->post('/connector/deployed', $registration);
        } catch (Throwable $error) {
            $this->error("Could not reach Polaris at {$target->url}: {$error->getMessage()}");

            return self::FAILURE;
        }

        $message = $response->json('message') ?? 'Polaris answered '.$response->status();
        if (! $response->successful()) {
            $this->error("Polaris refused the deploy of {$target->app}: {$message}");

            return self::FAILURE;
        }

        $this->info($message);

        return self::SUCCESS;
    }
}
