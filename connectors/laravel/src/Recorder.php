<?php

namespace Wident\Polaris;

use Illuminate\Contracts\Queue\Job;
use Illuminate\Queue\Events\JobExceptionOccurred;
use Illuminate\Queue\Events\JobFailed;
use Illuminate\Queue\Events\JobProcessed;
use Illuminate\Queue\Events\JobProcessing;
use Throwable;

/**
 * Turns what the worker reports about each attempt into events for Polaris, in the words
 * Polaris uses: succeeded, released, retrying or failed.
 */
final class Recorder
{
    /** The longest error kept, in characters. */
    private const MAX_ERROR = 20000;

    /** @var array<string, int> When each running attempt started, in nanoseconds. */
    private array $started = [];

    public function __construct(private readonly Buffer $buffer) {}

    public function processing(JobProcessing $event): void
    {
        $this->started[self::key($event->job)] = hrtime(true);
    }

    public function processed(JobProcessed $event): void
    {
        $job = $event->job;
        $outcome = match (true) {
            $job->hasFailed() => 'failed',
            $job->isReleased() => 'released',
            default => 'succeeded',
        };
        $duration = is_numeric($event->duration ?? null) ? (int) round((float) $event->duration) : null;

        $this->record($job, $outcome, $duration ?? $this->elapsed($job), null);
    }

    public function exceptionOccurred(JobExceptionOccurred $event): void
    {
        $job = $event->job;

        $this->record($job, $job->hasFailed() ? 'failed' : 'retrying', $this->elapsed($job), self::describe($event->exception));
    }

    /**
     * The failure of a job for good, which may come without a run: a job past its attempts, or
     * one its worker timed out on.
     */
    public function failed(JobFailed $event): void
    {
        $this->record($event->job, 'failed', null, self::describe($event->exception));
    }

    private function record(Job $job, string $outcome, ?int $durationMs, ?string $error): void
    {
        if (Target::current() === null) {
            return;
        }

        $this->buffer->push([
            'job_id' => self::jobId($job),
            'name' => $job->resolveName(),
            'connection' => (string) $job->getConnectionName(),
            'queue' => (string) $job->getQueue(),
            'attempt' => max(1, (int) $job->attempts()),
            'outcome' => $outcome,
            'duration_ms' => $durationMs,
            'error' => $error,
            'finished_at' => time(),
            'tags' => array_values(array_map(strval(...), (array) ($job->payload()[Tags::PAYLOAD_KEY] ?? []))),
        ], (int) config('polaris.buffer_limit', 5000));

        $this->buffer->flushIfDue();
    }

    /** Milliseconds since the attempt started, once, or null when its start was not seen. */
    private function elapsed(Job $job): ?int
    {
        $key = self::key($job);
        $started = $this->started[$key] ?? null;
        unset($this->started[$key]);

        return $started === null ? null : intdiv(hrtime(true) - $started, 1_000_000);
    }

    /** The job's ID as its failed row keeps it: the payload's UUID, else the queue's own ID. */
    public static function jobId(Job $job): string
    {
        return (string) ($job->uuid() ?? $job->getJobId());
    }

    private static function key(Job $job): string
    {
        return self::jobId($job).':'.$job->attempts();
    }

    private static function describe(Throwable $error): string
    {
        $text = $error::class.': '.$error->getMessage()."\n".$error->getTraceAsString();

        return mb_substr($text, 0, self::MAX_ERROR);
    }
}
