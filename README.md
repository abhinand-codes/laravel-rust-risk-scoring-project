# Laravel + Rust: incremental GRC risk-scoring migration

A personal project demonstrating the pattern Laravel announced three weeks
before this was built (Laravel Rust, public beta, December 1, 2026): a
Laravel PHP app and a **Laravel Rust** app running side by side, sharing a
single database, with the heaviest recurring job — composite risk-score
recomputation across every open compliance finding — moved to the Rust side
first, exactly as Laravel's own incremental-adoption guidance describes.

This mirrors a real problem in enterprise GRC platforms (audit/risk
management software): a legacy cron job that recomputes risk scores across
every open finding gets slower as the dataset grows, and nobody wants to
rewrite the whole case-management app to fix it.

## Layout

rust-risk-engine/     A real Laravel Rust (laravel-rust crate v0.5.0) app:
                       migration, Finding model, findings:seed and
                       risk:recompute console commands.

php-risk-cron/         The "legacy" side: plain PHP/PDO standing in for a
                       Laravel Eloquent cron (see note below on why), running
                       the identical seed + recompute workload.

shared/database.sqlite  One SQLite file BOTH apps point at — the actual
                       shared-database pattern, not just a similar-looking
                       demo.

## Important: what's verified vs. what needs your machine

This was built and researched in a sandboxed cloud workspace whose network
allowlist blocks two hosts needed to fully build both sides:

- static.rust-lang.org — needed to update rustup past Rust 1.97. Laravel
  Rust (all published versions, 0.1.0 through the current 0.5.0) requires
  Rust 1.99+, so the Rust side could not be compiled there.
- packagist.org — needed for composer create-project laravel/laravel, so
  a real Laravel Eloquent install wasn't possible there either.

Neither restriction exists on this machine. rust-risk-engine/ was written
directly from the laravel-rust crate's own bundled docs and source (pulled
via cargo info / the crates.io registry) — not guessed — but never actually
compiled. php-risk-cron/ IS verified: run in that sandbox end to end,
seeding 20000 findings and recomputing scores in 10.777s (1855.8
findings/sec).

## The risk-scoring formula (same on both sides)

risk_score = severity * 3.0
           + likelihood * 2.5
           + min(days_open / 30, 5) * 2.0
           + repeat_count * 1.5
