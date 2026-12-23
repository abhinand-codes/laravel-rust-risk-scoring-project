<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Model;

class Finding extends Model
{
    protected $guarded = [];

    protected function casts(): array
    {
        return [
            'risk_score' => 'float',
            'scored_at' => 'datetime',
        ];
    }

    public function computeRiskScore(): float
    {
        $timeFactor = min($this->days_open / 30.0, 5.0);

        return $this->severity * 3.0
            + $this->likelihood * 2.5
            + $timeFactor * 2.0
            + $this->repeat_count * 1.5;
    }
}
