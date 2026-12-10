<?php

namespace Wident\Polaris;

use Illuminate\Http\Client\PendingRequest;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Str;

/**
 * Where the connector sends, once everything it needs is set.
 */
final class Target
{
    /** The header that names the application, next to Polaris's key as bearer token. */
    public const APP_HEADER = 'X-Polaris-App';

    public function __construct(
        public readonly string $url,
        public readonly string $app,
        public readonly string $key,
    ) {}

    /**
     * The target, or null when the connector is off or a setting is missing.
     */
    public static function current(): ?self
    {
        $config = config('polaris');
        $url = trim((string) ($config['url'] ?? ''));
        $key = trim((string) ($config['key'] ?? ''));

        if (! filter_var($config['enabled'] ?? true, FILTER_VALIDATE_BOOLEAN) || $url === '' || $key === '') {
            return null;
        }

        return new self(rtrim($url, '/'), self::appName(), $key);
    }

    /**
     * The application's name in Polaris: POLARIS_APP, or APP_NAME as a slug.
     */
    public static function appName(): string
    {
        $app = trim((string) config('polaris.app', ''));

        return $app !== '' ? $app : Str::slug((string) config('app.name', 'laravel'));
    }

    /**
     * A request to Polaris, signed with the key and naming the application.
     */
    public function request(int $timeout = 10): PendingRequest
    {
        return Http::baseUrl($this->url)
            ->withToken($this->key)
            ->withHeaders([self::APP_HEADER => $this->app])
            ->acceptJson()
            ->connectTimeout(min(3, $timeout))
            ->timeout($timeout);
    }
}
