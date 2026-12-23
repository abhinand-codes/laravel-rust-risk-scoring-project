<?php

namespace App\Console\Commands;

use App\Models\Finding;
use Illuminate\Console\Attributes\Description;
use Illuminate\Console\Attributes\Signature;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\DB;

#[Signature('risk:recompute')]
#[Description('Recompute risk_score for every finding (Eloquent chunkById + save per row)')]
class RecomputeRisk extends Command
{
    public function handle(): int
    {
        $started = microtime(true);
        $processed = 0;

        DB::transaction(function () use (&$processed) {
            Finding::chunkById(500, function ($findings) use (&$processed) {
                foreach ($findings as $finding) {
                    $finding->risk_score = $finding->computeRiskScore();
                    $finding->scored_at = now();
                    $finding->save();

                    $processed++;
                }
            });
        });

        $elapsed = microtime(true) - $started;
        $rate = $elapsed > 0 ? $processed / $elapsed : 0;

        $this->info(sprintf(
            'Recomputed risk scores for %d findings in %.3fs (%.1f findings/sec).',
            $processed,
            $elapsed,
            $rate
        ));

        return self::SUCCESS;
    }
}
