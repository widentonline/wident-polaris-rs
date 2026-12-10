<?php

namespace Wident\Polaris;

use Carbon\CarbonImmutable;
use Illuminate\Database\Query\Builder;
use Illuminate\Support\Facades\DB;
use Throwable;

/**
 * The application's failed jobs and batches, read from the tables its queue configuration names.
 */
final class Tables
{
    /** The most failed jobs one sync carries, newest first. */
    private const MAX_FAILED = 5000;

    /** How far back a sync reaches for batches, in days. */
    private const BATCH_DAYS = 7;

    /** The failed jobs table, or null when failed jobs are kept elsewhere or not at all. */
    private function failedTable(): ?Builder
    {
        if (! in_array(config('queue.failed.driver'), ['database', 'database-uuids'], true)) {
            return null;
        }

        return DB::connection(config('queue.failed.database'))->table((string) config('queue.failed.table', 'failed_jobs'));
    }

    public function failedCount(): int
    {
        try {
            return $this->failedTable()?->count() ?? (int) app('queue.failer')->count();
        } catch (Throwable) {
            return 0;
        }
    }

    /**
     * The failed jobs, newest first. Each carries the ID `queue:retry` and `queue:forget` take:
     * the UUID with the `database-uuids` driver, the row's ID with `database`.
     *
     * @return list<array<string, mixed>>
     */
    public function failedJobs(): array
    {
        $table = $this->failedTable();
        if ($table === null) {
            return [];
        }
        $uuids = config('queue.failed.driver') === 'database-uuids';

        return $table->orderByDesc('id')->limit(self::MAX_FAILED)->get()->map(fn (object $row) => [
            'id' => (int) $row->id,
            'job_id' => $uuids && ($row->uuid ?? null) ? (string) $row->uuid : (string) $row->id,
            'connection' => (string) $row->connection,
            'queue' => (string) $row->queue,
            'payload' => (string) $row->payload,
            'error' => (string) $row->exception,
            'failed_at' => CarbonImmutable::parse($row->failed_at)->getTimestamp(),
        ])->values()->all();
    }

    /**
     * The batches created in the last days, newest first. An application without the batches
     * table has none.
     *
     * @return list<array<string, mixed>>
     */
    public function batches(): array
    {
        try {
            $rows = DB::connection(config('queue.batching.database'))
                ->table((string) config('queue.batching.table', 'job_batches'))
                ->where('created_at', '>=', now()->subDays(self::BATCH_DAYS)->getTimestamp())
                ->orderByDesc('created_at')
                ->get();
        } catch (Throwable) {
            return [];
        }

        $time = fn ($value) => $value === null ? null : (int) $value;

        return $rows->map(fn (object $row) => [
            'id' => (string) $row->id,
            'name' => $row->name === '' ? null : $row->name,
            'total_jobs' => (int) $row->total_jobs,
            'pending_jobs' => (int) $row->pending_jobs,
            'failed_jobs' => (int) $row->failed_jobs,
            'created_at' => (int) $row->created_at,
            'cancelled_at' => $time($row->cancelled_at),
            'finished_at' => $time($row->finished_at),
        ])->values()->all();
    }
}
