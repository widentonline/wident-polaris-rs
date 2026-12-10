<?php

namespace Wident\Polaris\Console;

use Illuminate\Console\Command;
use Wident\Polaris\Tables;

/**
 * Prints the failed jobs and the recent batches, as JSON, for Polaris.
 */
final class SyncCommand extends Command
{
    protected $signature = 'polaris:sync';

    protected $description = 'Print the failed jobs and the recent batches, as JSON, for Polaris';

    public function handle(Tables $tables): int
    {
        $this->line(json_encode([
            'failed_jobs' => $tables->failedJobs(),
            'batches' => $tables->batches(),
        ], JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_INVALID_UTF8_SUBSTITUTE));

        return self::SUCCESS;
    }
}
