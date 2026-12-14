<?php

namespace Wident\Polaris\Tests;

use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\Artisan;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Queue;
use Orchestra\Testbench\Attributes\WithMigration;
use Orchestra\Testbench\TestCase;
use Wident\Polaris\Buffer;
use Wident\Polaris\PolarisServiceProvider;
use Wident\Polaris\Tags;

require_once __DIR__.'/Jobs.php';

#[WithMigration('queue')]
final class ConnectorTest extends TestCase
{
    use RefreshDatabase;

    private const KEY = 'polaris-test-key-0123456789abcdef0123';

    protected function getPackageProviders($app): array
    {
        return [PolarisServiceProvider::class];
    }

    protected function defineEnvironment($app): void
    {
        $app['config']->set('app.name', 'Shop PHP');
        $app['config']->set('queue.default', 'database');
        $app['config']->set('queue.failed.driver', 'database-uuids');
        $app['config']->set('polaris.url', 'http://polaris.test');
        $app['config']->set('polaris.key', self::KEY);
    }

    /** Runs the worker until the queue is empty, then sends what it collected, as it would on stop. */
    private function work(string $queues = 'default'): void
    {
        Artisan::call('queue:work', ['--stop-when-empty' => true, '--queue' => $queues]);
        $this->app->make(Buffer::class)->flush();
    }

    /** @return list<array<string, mixed>> */
    private function sentEvents(): array
    {
        return Http::recorded()
            ->filter(fn (array $pair) => str_ends_with($pair[0]->url(), '/connector/events'))
            ->flatMap(fn (array $pair) => $pair[0]->data()['events'])
            ->values()
            ->all();
    }

    public function test_sends_every_attempt_to_polaris_signed_with_the_key(): void
    {
        Http::fake();
        SendReceipt::dispatch(1);
        ChargeCard::dispatch(2);

        $this->work();

        $events = collect($this->sentEvents())->keyBy('name');
        $this->assertSame('succeeded', $events[SendReceipt::class]['outcome']);
        $this->assertIsInt($events[SendReceipt::class]['duration_ms']);
        $this->assertSame(1, $events[SendReceipt::class]['attempt']);
        $this->assertSame(['Order:1', 'receipts'], $events[SendReceipt::class]['tags'], 'the job\'s own tags()');

        $failed = $events[ChargeCard::class];
        $this->assertSame('failed', $failed['outcome'], 'the failure and its run arrive as one event');
        $this->assertStringContainsString('was declined', $failed['error']);
        $this->assertIsInt($failed['duration_ms']);
        $this->assertCount(2, $events);

        Http::assertSent(fn (Request $request) => $request->hasHeader('Authorization', 'Bearer '.self::KEY)
            && $request->hasHeader('X-Polaris-App', 'shop-php'));
    }

    public function test_keeps_the_events_while_polaris_does_not_answer(): void
    {
        $down = true;
        Http::fake(function () use (&$down) {
            return $down ? Http::response(null, 503) : Http::response();
        });
        SendReceipt::dispatch(1);

        $this->work();
        $this->assertCount(1, $this->app->make(Buffer::class)->pending());

        $down = false;
        $this->assertTrue($this->app->make(Buffer::class)->flush());
        $this->assertSame([], $this->app->make(Buffer::class)->pending());
    }

    public function test_sends_nothing_until_polaris_is_configured(): void
    {
        Http::fake();
        config(['polaris.url' => null]);
        SendReceipt::dispatch(1);

        $this->work();

        Http::assertNothingSent();
    }

    public function test_probes_the_queues_with_their_sizes_and_paused_state(): void
    {
        SendReceipt::dispatch(1);
        SendReceipt::dispatch(2)->onQueue('mail');
        Queue::pause('database', 'mail');

        Artisan::call('polaris:probe', ['queues' => ['mail', 'database:images']]);
        $probe = json_decode(Artisan::output(), true, flags: JSON_THROW_ON_ERROR);

        $this->assertSame('database', $probe['default_connection']);
        $queues = collect($probe['queues'])->keyBy('queue');
        $this->assertSame(['default', 'images', 'mail'], $queues->keys()->all());
        $this->assertSame(1, $queues['default']['sizes']['pending']);
        $this->assertSame(1, $queues['mail']['sizes']['pending']);
        $this->assertTrue($queues['mail']['paused']);
        $this->assertFalse($queues['default']['paused']);
        $this->assertSame(0, $probe['failed_jobs']);
    }

    public function test_syncs_the_failed_jobs_with_the_id_queue_retry_takes(): void
    {
        Http::fake();
        ChargeCard::dispatch(7);
        $this->work();

        Artisan::call('polaris:sync');
        $report = json_decode(Artisan::output(), true, flags: JSON_THROW_ON_ERROR);

        $this->assertCount(1, $report['failed_jobs']);
        $failed = $report['failed_jobs'][0];
        $this->assertIsInt($failed['id']);
        $this->assertMatchesRegularExpression('/^[0-9a-f-]{36}$/', $failed['job_id']);
        $this->assertStringContainsString('ChargeCard', $failed['payload']);
        $this->assertStringContainsString('declined', $failed['error']);
        $this->assertSame([], $report['batches']);
    }

    public function test_registers_the_application_on_deploy(): void
    {
        Http::fake(['*' => Http::response(['message' => 'Polaris restarts the workers of shop-php.'])]);
        file_put_contents(base_path('polaris.toml'), "[[workers]]\nqueues = ['mail']\n");

        try {
            $this->artisan('polaris:deployed')
                ->expectsOutputToContain('Polaris restarts the workers of shop-php.')
                ->assertSuccessful();
        } finally {
            unlink(base_path('polaris.toml'));
        }

        Http::assertSent(fn (Request $request) => $request->url() === 'http://polaris.test/connector/deployed'
            && $request['app'] === 'shop-php'
            && $request['runtime'] === 'php'
            && $request['dir'] === base_path()
            && $request['environment'] === 'testing'
            && $request['command'] === [PHP_BINARY, base_path('artisan')]
            && str_contains($request['config'], "queues = ['mail']"));
    }

    public function test_a_deploy_polaris_refuses_fails_the_deploy_script(): void
    {
        Http::fake(['*' => Http::response(['message' => 'polaris.toml: workers[0]: `concurrency` must be at least 1'], 422)]);

        $this->artisan('polaris:deployed')
            ->expectsOutputToContain('concurrency')
            ->assertFailed();
    }

    public function test_leaves_polaris_when_asked(): void
    {
        Http::fake(['*' => Http::response(['message' => 'shop-php left Polaris.'])]);

        $this->artisan('polaris:leave')->assertSuccessful();

        Http::assertSent(fn (Request $request) => $request->url() === 'http://polaris.test/connector/leave'
            && $request->hasHeader('X-Polaris-App', 'shop-php'));
    }

    public function test_folds_a_late_failure_into_the_attempt(): void
    {
        $merged = Buffer::absorb(
            ['outcome' => 'failed', 'duration_ms' => null, 'error' => 'declined', 'finished_at' => 10],
            ['outcome' => 'succeeded', 'duration_ms' => 40, 'error' => null, 'finished_at' => 9],
        );

        $this->assertSame(['outcome' => 'failed', 'duration_ms' => 40, 'error' => 'declined', 'finished_at' => 10, 'tags' => []], $merged);
    }

    public function test_tags_a_job_by_the_models_it_holds(): void
    {
        $this->assertSame(
            [Customer::class.':42'],
            Tags::for(new WelcomeCustomer((new Customer)->forceFill(['id' => 42]))),
        );
        $this->assertSame([], Tags::for('not a job'));
    }

    public function test_keeps_a_job_retried_in_the_same_batch_apart_from_its_failure(): void
    {
        $buffer = new Buffer;
        $event = fn (string $outcome, ?int $duration): array => [
            'job_id' => 'a', 'attempt' => 1, 'outcome' => $outcome, 'duration_ms' => $duration,
            'error' => null, 'finished_at' => 1, 'tags' => [],
        ];

        $buffer->push($event('failed', 30), 100);
        $buffer->push($event('failed', null), 100);
        $buffer->push($event('succeeded', 25), 100);

        $this->assertSame(['failed', 'succeeded'], array_column($buffer->pending(), 'outcome'));
    }
}
