<?php

namespace Wident\Polaris;

use Illuminate\Broadcasting\BroadcastEvent;
use Illuminate\Database\Eloquent\Collection as EloquentCollection;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Events\CallQueuedListener;
use Illuminate\Mail\SendQueuedMailable;
use Illuminate\Notifications\SendQueuedNotifications;
use ReflectionClass;
use Throwable;

/**
 * What a job is about, as Horizon tags it: the job's own `tags()`, or else the Eloquent models it
 * holds, as `App\Models\Order:42`. Read when the job is dispatched and carried in its payload, so
 * the worker reports them without loading anything.
 */
final class Tags
{
    /** The payload key the tags travel under. */
    public const PAYLOAD_KEY = 'polaris_tags';

    /** The most tags one job carries. */
    private const MOST = 20;

    /** @return list<string> */
    public static function for(mixed $job): array
    {
        if (! is_object($job)) {
            return [];
        }

        try {
            $tags = [];

            foreach (self::targets($job) as $target) {
                $tags = [...$tags, ...(method_exists($target, 'tags') ? (array) $target->tags() : self::models($target))];
            }

            return array_slice(array_values(array_unique(array_map(strval(...), $tags))), 0, self::MOST);
        } catch (Throwable) {
            // A tag is never worth a dispatch.
            return [];
        }
    }

    /**
     * The objects whose tags count: the job, or what a framework wrapper queues on its behalf.
     *
     * @return list<object>
     */
    private static function targets(object $job): array
    {
        return match (true) {
            $job instanceof SendQueuedMailable => [$job->mailable],
            $job instanceof SendQueuedNotifications => [$job->notification, ...self::asList($job->notifiables)],
            $job instanceof BroadcastEvent => [$job->event],
            $job instanceof CallQueuedListener => array_values(array_filter($job->data, is_object(...))),
            default => [$job],
        };
    }

    /** @return list<string> */
    private static function models(object $target): array
    {
        if ($target instanceof Model) {
            return [self::model($target)];
        }

        $tags = [];
        foreach ((new ReflectionClass($target))->getProperties() as $property) {
            if ($property->isStatic() || ! $property->isInitialized($target)) {
                continue;
            }

            foreach (self::asList($property->getValue($target)) as $value) {
                if ($value instanceof Model) {
                    $tags[] = self::model($value);
                }
            }
        }

        return $tags;
    }

    private static function model(Model $model): string
    {
        return $model::class.':'.$model->getKey();
    }

    /** @return list<mixed> */
    private static function asList(mixed $value): array
    {
        return match (true) {
            $value instanceof EloquentCollection => $value->all(),
            is_array($value) => array_values($value),
            default => [$value],
        };
    }
}
