<?php

namespace Wident\Polaris\Console;

use Illuminate\Console\Command;
use Wident\Polaris\Queues;
use Wident\Polaris\Tables;

/**
 * Prints the queues' sizes and whether each is paused, as JSON, for Polaris.
 */
final class ProbeCommand extends Command
{
    protected $signature = 'polaris:probe {queues?* : Queues to look at besides the default one, as connection:queue}';

    protected $description = 'Print the queues\' sizes and whether each is paused, as JSON, for Polaris';

    public function handle(Queues $queues, Tables $tables): int
    {
        $this->line(json_encode([
            'default_connection' => (string) config('queue.default'),
            'queues' => $queues->probe($this->argument('queues') ?? []),
            'failed_jobs' => $tables->failedCount(),
        ], JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE));

        return self::SUCCESS;
    }
}
