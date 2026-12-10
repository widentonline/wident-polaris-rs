<?php

namespace Wident\Polaris\Tests;

use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Foundation\Queue\Queueable;
use RuntimeException;

class SendReceipt implements ShouldQueue
{
    use Queueable;

    public function __construct(public int $order) {}

    public function handle(): void {}
}

class ChargeCard implements ShouldQueue
{
    use Queueable;

    public $tries = 1;

    public function __construct(public int $order) {}

    public function handle(): void
    {
        throw new RuntimeException("The card for order {$this->order} was declined.");
    }
}
