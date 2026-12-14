<?php

namespace Wident\Polaris\Tests;

use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Foundation\Queue\Queueable;
use RuntimeException;

class SendReceipt implements ShouldQueue
{
    use Queueable;

    public function __construct(public int $order) {}

    public function handle(): void {}

    /** @return list<string> */
    public function tags(): array
    {
        return ["Order:{$this->order}", 'receipts'];
    }
}

class Customer extends Model
{
    protected $guarded = [];
}

/** Holds a model and says nothing of its tags: the model is the tag. */
class WelcomeCustomer implements ShouldQueue
{
    use Queueable;

    public function __construct(protected Customer $customer) {}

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
