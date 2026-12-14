<?php

namespace Wident\Polaris;

use Illuminate\Support\Facades\Log;
use Throwable;

/**
 * The job events a worker finished, waiting to go to Polaris.
 *
 * Events are folded together per attempt, so a failure reported apart from its measured run
 * arrives as one event. The buffer is sent every few seconds as the worker loops, and once more
 * when it stops: nothing here waits on Polaris while a job runs.
 */
final class Buffer
{
    /** The most events one request carries. */
    private const BATCH = 500;

    /** Seconds between two sends. */
    private const EVERY = 2.0;

    /** @var list<array<string, mixed>> */
    private array $events = [];

    private float $sentAt = 0.0;

    /**
     * Adds an event, folding it into the one already waiting for the same attempt.
     *
     * @param  array<string, mixed>  $event
     */
    public function push(array $event, int $limit): void
    {
        for ($index = count($this->events) - 1; $index >= 0; $index--) {
            $waiting = $this->events[$index];

            // The rest of the same attempt: an attempt sends two events only when it fails the
            // job for good, its measured run and the unmeasured failure. Anything else under the
            // same ID and attempt is another run, such as a job retried soon after it failed.
            if ($waiting['job_id'] === $event['job_id']
                && $waiting['attempt'] === $event['attempt']
                && ($waiting['duration_ms'] === null) !== ($event['duration_ms'] === null)) {
                $this->events[$index] = self::absorb($waiting, $event);

                return;
            }
        }

        $this->events[] = $event;
        $this->trim($limit);
    }

    /**
     * A later event for the same attempt folded into an earlier one: a failure wins over what the
     * other said, and so do a measured duration and an error.
     *
     * @param  array<string, mixed>  $earlier
     * @param  array<string, mixed>  $later
     * @return array<string, mixed>
     */
    public static function absorb(array $earlier, array $later): array
    {
        if ($later['outcome'] === 'failed' || $earlier['outcome'] !== 'failed') {
            $earlier['outcome'] = $later['outcome'];
        }
        $earlier['duration_ms'] = $later['duration_ms'] ?? $earlier['duration_ms'];
        $earlier['error'] = $later['error'] ?? $earlier['error'];
        $earlier['finished_at'] = max($earlier['finished_at'], $later['finished_at']);
        $earlier['tags'] = array_values(array_unique([...($earlier['tags'] ?? []), ...($later['tags'] ?? [])]));

        return $earlier;
    }

    /** @return list<array<string, mixed>> */
    public function pending(): array
    {
        return $this->events;
    }

    /**
     * Sends what waits, unless the last send was a moment ago.
     */
    public function flushIfDue(): void
    {
        if (microtime(true) - $this->sentAt >= self::EVERY) {
            $this->flush();
        }
    }

    /**
     * Sends every waiting event to Polaris, in batches. Events that do not go stay for the next
     * send, ahead of newer ones. Never throws: the worker goes on whatever Polaris does.
     */
    public function flush(): bool
    {
        $this->sentAt = microtime(true);
        $target = Target::current();

        if ($target === null) {
            $this->events = [];

            return true;
        }

        while ($this->events !== []) {
            $batch = array_slice($this->events, 0, self::BATCH);

            try {
                $response = $target->request()->post('/connector/events', ['events' => $batch]);
                $failure = $response->successful() ? null : 'Polaris answered '.$response->status();
            } catch (Throwable $error) {
                $failure = $error->getMessage();
            }

            if ($failure !== null) {
                Log::debug('Could not send job events to Polaris: '.$failure);

                return false;
            }

            $this->events = array_slice($this->events, count($batch));
        }

        return true;
    }

    private function trim(int $limit): void
    {
        $over = count($this->events) - max(1, $limit);

        if ($over > 0) {
            $this->events = array_slice($this->events, $over);
            Log::warning("Polaris did not answer, so the oldest {$over} job event(s) were dropped.");
        }
    }
}
