<?php

namespace Wident\Polaris;

use Illuminate\Queue\Events\JobExceptionOccurred;
use Illuminate\Queue\Events\JobFailed;
use Illuminate\Queue\Events\JobProcessed;
use Illuminate\Queue\Events\JobProcessing;
use Illuminate\Queue\Events\Looping;
use Illuminate\Queue\Events\WorkerStopping;
use Illuminate\Queue\Queue;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\ServiceProvider;

/**
 * Registers the settings, the listeners that collect each job attempt and send them to Polaris,
 * and the polaris:probe, polaris:sync, polaris:deployed and polaris:leave commands.
 */
final class PolarisServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        $this->mergeConfigFrom(__DIR__.'/../config/polaris.php', 'polaris');

        $this->app->singleton(Buffer::class);
        $this->app->singleton(Recorder::class);
    }

    public function boot(): void
    {
        $this->publishes([__DIR__.'/../config/polaris.php' => config_path('polaris.php')], 'polaris-config');

        // Tagged as the job is dispatched, while it is still an object; the worker reads them back.
        Queue::createPayloadUsing(fn ($connection, $queue, array $payload): array => [
            Tags::PAYLOAD_KEY => Tags::for($payload['data']['command'] ?? null),
        ]);

        Event::listen(JobProcessing::class, [Recorder::class, 'processing']);
        Event::listen(JobProcessed::class, [Recorder::class, 'processed']);
        Event::listen(JobExceptionOccurred::class, [Recorder::class, 'exceptionOccurred']);
        Event::listen(JobFailed::class, [Recorder::class, 'failed']);

        // The worker loops even while idle: send what waits, and all of it as the worker stops.
        Event::listen(Looping::class, fn () => $this->app->make(Buffer::class)->flushIfDue());
        Event::listen(WorkerStopping::class, fn () => $this->app->make(Buffer::class)->flush());
        $this->app->terminating(fn () => $this->app->make(Buffer::class)->flush());

        if ($this->app->runningInConsole()) {
            $this->commands([
                Console\ProbeCommand::class,
                Console\SyncCommand::class,
                Console\DeployedCommand::class,
                Console\LeaveCommand::class,
            ]);
        }
    }
}
