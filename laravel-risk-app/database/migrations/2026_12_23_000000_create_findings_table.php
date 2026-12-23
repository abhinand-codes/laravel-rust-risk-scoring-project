<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // The shared SQLite file may already contain this table (created by the
        // Rust app's migration), so don't fail if it's there.
        if (Schema::hasTable('findings')) {
            return;
        }

        Schema::create('findings', function (Blueprint $table) {
            $table->id();
            $table->string('title');
            $table->integer('severity');
            $table->integer('likelihood');
            $table->integer('days_open');
            $table->integer('repeat_count');
            $table->double('risk_score')->nullable();
            $table->timestamp('scored_at')->nullable();
            $table->timestamps();

            $table->index('risk_score');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('findings');
    }
};
