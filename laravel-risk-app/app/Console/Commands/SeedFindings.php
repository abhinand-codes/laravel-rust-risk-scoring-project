<?php

namespace App\Console\Commands;

use App\Models\Finding;
use Illuminate\Console\Attributes\Description;
use Illuminate\Console\Attributes\Signature;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\DB;

#[Signature('findings:seed {count=20000}')]
#[Description('Seed synthetic findings (mirrors php-risk-cron/seed.php)')]
class SeedFindings extends Command
{
    public function handle(): int
    {
        $count = (int) $this->argument('count');

        Finding::query()->delete();

        mt_srand(42);

        $now = now()->toDateTimeString();

        DB::transaction(function () use ($count, $now) {
            $batch = [];

            for ($i = 1; $i <= $count; $i++) {
                $batch[] = [
                    'title' => "Finding #{$i}",
                    'severity' => mt_rand(1, 5),
                    'likelihood' => mt_rand(1, 5),
                    'days_open' => mt_rand(0, 400),
                    'repeat_count' => mt_rand(0, 6),
                    'created_at' => $now,
                    'updated_at' => $now,
                ];

                if (count($batch) === 500) {
                    Finding::insert($batch);
                    $batch = [];
                }
            }

            if ($batch !== []) {
                Finding::insert($batch);
            }
        });

        $this->info("Seeded {$count} findings.");

        return self::SUCCESS;
    }
}
