<?php

namespace Wident\Polaris;

use Illuminate\Support\Facades\Queue;
use Throwable;

/**
 * How full each queue is now, and whether it is paused.
 */
final class Queues
{
    /**
     * Every queue asked for, as `connection:queue` or a bare queue on the default connection,
     * and the default connection's default queue, each once.
     *
     * @param  list<string>  $asked
     * @return list<array<string, mixed>>
     */
    public function probe(array $asked): array
    {
        $queues = [];

        if (($default = $this->defaultQueue()) !== null) {
            $queues[] = $default;
        }
        foreach ($asked as $value) {
            if (($queue = $this->parse($value)) !== null) {
                $queues[] = $queue;
            }
        }

        $queues = array_values(array_unique($queues, SORT_REGULAR));
        sort($queues);

        return array_map(fn (array $queue) => [
            'connection' => $queue[0],
            'queue' => $queue[1],
            'sizes' => $this->sizes($queue[0], $queue[1]),
            'paused' => $this->paused($queue[0], $queue[1]),
        ], $queues);
    }

    /** @return array{0: string, 1: string}|null */
    private function parse(string $value): ?array
    {
        $value = trim($value);
        [$connection, $queue] = str_contains($value, ':')
            ? array_map('trim', explode(':', $value, 2))
            : [(string) config('queue.default'), $value];

        return $connection !== '' && $queue !== '' ? [$connection, $queue] : null;
    }

    /** @return array{0: string, 1: string}|null */
    private function defaultQueue(): ?array
    {
        $connection = (string) config('queue.default');
        $driver = config("queue.connections.{$connection}.driver");

        if ($driver === null || in_array($driver, ['sync', 'null', 'deferred', 'background'], true)) {
            return null;
        }

        return [$connection, (string) config("queue.connections.{$connection}.queue", 'default')];
    }

    /**
     * How many jobs the queue holds, or null when its driver cannot count them or the connection
     * is not one the application has.
     *
     * @return array<string, mixed>|null
     */
    private function sizes(string $connection, string $queue): ?array
    {
        try {
            $backend = Queue::connection($connection);

            if (! method_exists($backend, 'pendingSize')) {
                return [
                    'pending' => (int) $backend->size($queue),
                    'delayed' => 0,
                    'reserved' => 0,
                    'wait_seconds' => null,
                    'approximate' => true,
                ];
            }

            $oldest = method_exists($backend, 'creationTimeOfOldestPendingJob')
                ? $backend->creationTimeOfOldestPendingJob($queue)
                : null;

            return [
                'pending' => (int) $backend->pendingSize($queue),
                'delayed' => (int) $backend->delayedSize($queue),
                'reserved' => (int) $backend->reservedSize($queue),
                'wait_seconds' => is_numeric($oldest) ? max(0, time() - (int) $oldest) : null,
                'approximate' => config("queue.connections.{$connection}.driver") === 'sqs',
            ];
        } catch (Throwable) {
            return null;
        }
    }

    private function paused(string $connection, string $queue): bool
    {
        try {
            $manager = app('queue');

            return method_exists($manager, 'isPaused') && (bool) $manager->isPaused($connection, $queue);
        } catch (Throwable) {
            return false;
        }
    }
}
