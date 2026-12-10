<?php

return [

    /*
    |--------------------------------------------------------------------------
    | Wident Polaris
    |--------------------------------------------------------------------------
    |
    | Polaris runs this application's queue workers and shows its jobs. The
    | application registers itself on each deploy with `polaris:deployed`,
    | which sends the `polaris.toml` at the root of the application.
    |
    */

    // Off, the connector sends nothing. Its commands still answer Polaris.
    'enabled' => env('POLARIS_ENABLED', true),

    // Polaris's address as this server reaches it, such as http://10.0.0.5:8090.
    'url' => env('POLARIS_URL'),

    // The application's name in Polaris. APP_NAME as a slug when unset.
    'app' => env('POLARIS_APP'),

    // Polaris's key, the same for every application on its server.
    'key' => env('POLARIS_KEY'),

    // The most job events kept in memory while Polaris does not answer.
    'buffer_limit' => (int) env('POLARIS_BUFFER_LIMIT', 5000),

];
