<?php

namespace Wident\Polaris\Console;

use Illuminate\Console\Command;
use Throwable;
use Wident\Polaris\Target;

/**
 * Takes the application off Polaris: its workers finish their jobs and stop.
 */
final class LeaveCommand extends Command
{
    protected $signature = 'polaris:leave';

    protected $description = 'Take the application off Polaris; the next polaris:deployed brings it back';

    public function handle(): int
    {
        $target = Target::current();
        if ($target === null) {
            $this->warn('Polaris is not configured: set POLARIS_URL and POLARIS_KEY.');

            return self::SUCCESS;
        }

        try {
            $response = $target->request(30)->post('/connector/leave');
        } catch (Throwable $error) {
            $this->error("Could not reach Polaris at {$target->url}: {$error->getMessage()}");

            return self::FAILURE;
        }

        $message = $response->json('message') ?? 'Polaris answered '.$response->status();
        $response->successful() ? $this->info($message) : $this->error($message);

        return $response->successful() ? self::SUCCESS : self::FAILURE;
    }
}
