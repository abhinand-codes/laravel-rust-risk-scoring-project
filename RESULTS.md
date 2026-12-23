# Results: PHP (PDO / Eloquent) vs Laravel Rust, risk-score recompute

> **Read section 7 first.** Sections 3-4 are the original per-row-commit run. That run turned
> out to be confounded (commit cost, and a durability-setting mismatch between the engines),
> and its headline "Rust ~8.7x faster" is superseded by the transaction-batched rerun in section 7.

Run on 2026-12-23. Windows 11, PHP 8.3.30 (CLI, ZTS, no opcache/xdebug), Laravel 13.49.0,
Rust 1.100.1 (release build), laravel-rust 0.5.0. One shared SQLite file
(`shared/database.sqlite`), 20,000 findings, all three engines doing a per-row
`UPDATE` in 500-row id chunks.

## 1. Did the Rust side compile cleanly?

**No, but close: 3 errors in 2 files, ~3 edits, all fixed against the crate's bundled docs
(`laravel-rust-0.5.0/docs/`).** Everything else (Cargo.toml, build.rs, migration, model,
config, `app.rs`, `main.rs`, the `#[model]` / `row!` / `chunk_by_id` usage) compiled as
written. Dependencies resolved and built on Rust 1.100.1 with the VS 2019 Build Tools.

| File | Error | Cause | Fix (source: docs) |
|---|---|---|---|
| `console/recompute_risk_scores.rs` | E0596 cannot borrow `finding` as mutable | `update!` mutates the model; every doc example uses `let mut` / `Authenticated(mut user)` | `for finding in` -> `for mut finding in` |
| `console/seed_findings.rs` | E0106 missing lifetime + E0599 `value_parser` not satisfied for `&Connection` | In a `#[command]` fn, every parameter except `&mut Console` is a clap CLI argument (console.md, "Arguments and options"). There is no injected `&Connection`. | Removed the `db: &Connection` param |
| `console/seed_findings.rs` | (same call site) | `db.query("DELETE ...").statement()` depended on that param | `db::table("findings").truncate().await?` (queries.md, "Deletes"), plus `use laravel::db;` |

Behavioral note on the fix: `truncate` on SQLite deletes rows **and resets the autoincrement
counter** (per the docs); the original intent was just "clear the table", so this matches it.

## 2. Verification of the run

- `migrate` created `findings` in `shared/database.sqlite`.
- `findings:seed --count 20000` -> 20,000 rows, ranges correct (severity 1-5, days_open 0-400, repeat_count 0-6).
- After every recompute in the benchmark, I checked in SQL that all 20,000 rows had a non-null
  `risk_score` and that **0 rows differed from the formula by more than 1e-9**. This held for
  PDO, Eloquent and Rust in all 3 rounds.
- The Eloquent `findings` migration, run on a scratch DB, produced a table whose columns /
  types / nullability hash identically to the one Rust created.
- A fingerprint (md5 of id, severity, likelihood, days_open, repeat_count for all rows) was
  identical before and after every run, so all engines processed the same rows.

## 3. Eloquent vs PHP-PDO (sanity check)

Same machine, same data, medians of 3 interleaved rounds:

| | findings/sec (median) | time (median) | min - max findings/sec |
|---|---|---|---|
| PHP PDO (`php-risk-cron/recompute.php`) | **660.6** | 30.275s | 592.8 - 665.9 |
| PHP Eloquent (`chunkById(500)` + `save()` per row) | **485.5** | 41.191s | 477.1 - 537.8 |

Eloquent is about **27% slower** than raw PDO (about 1.36x the time): the expected direction
and a modest gap, so moving to real Eloquent did not change the picture drastically.

**Do not compare to the 1855.8 findings/sec baseline from the sandbox.** On this Windows
machine even raw PDO manages only ~660/sec, about 2.8x slower than that baseline. Different
hardware, OS and filesystem, so that number is not a like-for-like reference. (Why this
machine is slower was not investigated; per-row SQLite commit cost on NTFS is a plausible
but unmeasured suspect.)

## 4. Final: PHP (Eloquent) vs Rust, same data, same machine

| Round | Eloquent findings/sec | Rust findings/sec |
|---|---|---|
| 1 | 537.8 (37.187s) | 4230.2 (4.728s) |
| 2 | 477.1 (41.919s) | 3421.2 (5.846s) |
| 3 | 485.5 (41.191s) | 7086.4 (2.822s) |
| **median** | **485.5 (41.191s)** | **4230.2 (4.728s)** |

Median speedup: **Rust ~8.7x faster than Eloquent** (~6.4x faster than raw PDO). The range
over the 3 rounds is 7.0x (Rust round 2 vs Eloquent median) to 14.6x (Rust round 3 vs
Eloquent median). An earlier standalone Rust run (before the benchmark script) gave
4.720s / 4237.6 per sec, consistent with the median.

Caveats, so these numbers aren't over-read:
- **Rust was noisy**: 2.8s to 5.8s across rounds, a 2.1x spread, versus about 12% for the
  PHP engines. With n=3 the median is a weak estimate. More rounds would be needed for a
  confident figure.
- Rust's run times were read off the console by hand. My script's regex missed them because
  `console.success` doesn't go to a captured stdout. The three figures above are copied
  from the printed output; `bench_results.json` has zeros for Rust and should be ignored.
- All three engines write one auto-committed `UPDATE` per row. The workload is likely
  dominated by SQLite commit / disk I/O rather than language CPU cost (suggested by the Rust
  noise, but **not profiled**). Batching updates in a transaction would likely shrink the
  gap for all three. This benchmarks the job as written, not the best possible version.
- Single machine, single dataset (seed 42), PHP CLI without opcache.

## 5. Notes on laravel-rust 0.5.0

**Good**
- The crate ships its own docs and they were accurate: `chunk_by_id`, `row!` + `Model::insert`,
  `update!`, `db::table(..).truncate()`, `#[command]` with `#[arg(long, default_value_t)]` all
  worked exactly as documented. Reading `~/.cargo/registry/src/*/laravel-rust-0.5.0/docs/` was
  enough to fix every error; no source-diving needed.
- Almost the whole scaffold compiled first try, and the result was correct on all 20,000 rows.
- Interop with Laravel PHP is real: the Rust app and the Laravel app read and wrote the same
  SQLite file. Both use a `migrations` table with an identical schema, so the two share
  one migration log: after both ran, the table held the Rust migration (batch 1) and the
  Laravel one (batch 2). I did not test how either framework behaves when it sees the
  other's rows there beyond that.

**Rough edges**
- **Confusing error for a wrong parameter type in `#[command]`.** Injecting `&Connection`
  yields a clap `value_parser` trait-bound wall plus an unrelated "missing lifetime specifier"
  error. Nothing says "command parameters are CLI args". The docs explain it, but the
  compiler output doesn't point there.
- `update!` needing `mut` is standard Rust but easy to miss when iterating a stream of owned
  models; the compiler message was clear here.
- Timestamps written by Rust are RFC 3339 with offset (`2026-12-23T07:20:29.446263+00:00`),
  while Laravel PHP writes `Y-m-d H:i:s`. I saw this in the data but did not test whether
  Eloquent parses Rust-written timestamps back, so this is untested, not confirmed
  broken. Worth a test before sharing tables across the two in production.
- `console.success` output bypasses captured stdout in PowerShell, so scripting around its
  output needs care.

## 6. What changed vs the scaffold (for reproducibility)

- Rust: the 3 edits in section 1. Nothing else touched.
- New: `laravel-risk-app/` (Laravel 13.49.0 via composer). `.env`: `DB_DATABASE` ->
  `shared/database.sqlite`, session/cache/queue moved off the DB (`file`/`file`/`sync`) so the
  shared file isn't littered with framework tables. Added the `findings` migration (guarded
  with `Schema::hasTable` because Rust may have created the table first), `Finding` model with
  `computeRiskScore()`, `findings:seed {count=20000}` and `risk:recompute`
  (`chunkById(500)` + `save()` per row).
- Benchmark: seeded once with the Eloquent seeder (`mt_srand(42)`, same ranges as
  `seed.php`), then 3 interleaved rounds of PDO -> Eloquent -> Rust, resetting only
  `risk_score` and `scored_at` between runs. Script: the session scratchpad `bench.ps1`.

## 7. Rerun with one transaction per engine (supersedes sections 3-4)

**Change (and nothing else):** each engine's recompute now runs inside a single transaction.
- Rust: `db::begin()`, loop inside `transaction.scope(async |_| { .. })`, then `transaction.commit()`.
  `scope` is required: per the docs (database.md, "Managing a transaction yourself"), queries that
  don't go through `tx` (here `chunk_by_id` and `update!`) only join the transaction inside `scope`.
  Compiled clean on the first try.
- PHP PDO: `beginTransaction()` before the loop, `commit()` right after it.
- Eloquent: `DB::transaction(fn () => Finding::chunkById(500, ...))`.
- In all three the clock starts before the transaction opens and stops after the commit, so
  commit time is included for everyone.

Same dataset (not re-seeded; input fingerprint identical to the first run:
`13f6431734702ac2eb99b0654ba66feb`), `risk_score`/`scored_at` reset before every run, 3 interleaved
rounds, medians below.

| Engine | findings/sec (median) | time (median) | min - max findings/sec |
|---|---|---|---|
| PHP PDO | **201,866** | 0.099s | 181,567 - 243,147 |
| Rust (laravel-rust) | **37,499** | 0.533s | 34,258 - 39,424 |
| PHP Eloquent | **4,477** | 4.468s | 4,457 - 4,505 |

Correctness: after every one of the 9 runs, all 20,000 rows were non-null and matched the formula
(0 wrong at 1e-9), and a separate spot check of 500 random rows recomputed independently in PHP
had 0 bad. Transaction wrapping did not break results.

### What changed

| | before (per-row commit) | after (one transaction) | speedup from batching |
|---|---|---|---|
| PDO | 660.6/s | 201,866/s | ~306x |
| Eloquent | 485.5/s | 4,477/s | ~9.2x |
| Rust | 4,230/s | 37,499/s | ~8.9x |

**The ordering flipped.** Before: Rust > PDO > Eloquent. Now: **PDO > Rust > Eloquent.**
Hand-written PDO is about **5.4x faster than Rust** and about 45x faster than Eloquent. Rust
is about **8.4x faster than Eloquent**. That Rust-vs-Eloquent ratio is essentially unchanged
from the first run (8.7x), but the PDO result is the surprise.

### Why (explanations, none of this was profiled)

- **Per-row time now:** PDO ~5us, Rust ~27us, Eloquent ~223us.
- **PDO is nearly pure C.** It re-executes one prepared statement with bound parameters; there is
  no model hydration, dirty tracking, casting or event layer. With commits out of the way, the
  PHP interpreter isn't the bottleneck, SQLite is. This is a close-to-the-metal baseline, not an
  ORM, so it is not a fair stand-in for "PHP app code".
- **Rust is doing ORM-level work per row:** model hydration from the chunk, `update!` building
  and running a statement, async awaits, and (suggested only by a source comment in
  `sqlite.rs` mentioning a "worker thread") probably a thread hop per query. Unverified. A raw
  `db::query!` UPDATE would likely be much closer to PDO; I did not test it.
- **Eloquent** pays for model hydration, attribute casting, dirty checking, events, a Carbon
  `now()` per row, and a query-builder pass per `save()`.
- **The first run's gap was mostly I/O policy, not language.** Batching helped PDO ~306x but
  Eloquent and Rust only ~9x, because PDO's per-row time was almost entirely commit cost.

### Important caveat about the *first* run (durability mismatch)

laravel-rust opens every SQLite connection with **`journal_mode=WAL` and `synchronous=NORMAL`**
unless told otherwise (`laravel-rust-database-0.5.0/src/db/driver/sqlite.rs`, lines 437-449). PHP's
PDO connection uses SQLite's default **`synchronous=FULL`** (I read `2` back). The shared file is
persistently in WAL mode (Rust's migration set it), so all engines used WAL, but only PHP fsynced on
every commit. In the per-row-commit run that handed Rust a cheaper commit (about 0.2 ms/row vs about
1.5 ms/row for PDO). So the original "8.7x" was partly a durability-setting difference and should not
be quoted. With one commit per run, the setting no longer matters, which is why section 7 is the
cleaner comparison. (Also: Laravel's `config/database.php` leaves `journal_mode` and `synchronous`
at `null`, i.e. SQLite defaults.)

### Caveats on the new numbers

- PDO finishes in ~0.08-0.11s, so at n=3 its median is noisy (181k-243k/s). Treat it as
  "roughly 200k/s", not three significant figures. Rust (34k-39k) and Eloquent (4.46k-4.50k) were tight.
- Everything measured is the in-loop work (including begin/commit), not process start-up or
  framework boot, which would add fixed cost to the PHP artisan command and the Rust binary.
- One machine, one dataset, PHP CLI without opcache, single-writer SQLite. Not a statement about
  MySQL/Postgres or a networked database, where per-statement round-trip cost would change the picture.
- The Rust timings are captured this time (output redirected to a file); `bench2_results.json` is
  accurate for all three engines, unlike the first run's JSON.

### What this means for the claim

- Supported: **Rust (laravel-rust) ~8x faster than Eloquent** for this job, with commit overhead removed.
- **Not supported:** "Rust is faster than PHP" in general. A plain PDO loop beat laravel-rust's model
  path by ~5x on this workload. If the post compares against Eloquent specifically, say so.

## 8. Rust raw `db::query!` UPDATE vs model `update!`

**Added (and nothing else):** a separate command `risk:recompute-raw`
(`rust-risk-engine/src/console/recompute_risk_scores_raw.rs`, plus a `mod` line in `console/mod.rs`).
It is identical to `risk:recompute` (same `chunk_by_id(500)` read, same single transaction via
`db::begin()` + `scope` + `commit()`, same timing placement), except the per-row write is
`db::query!("UPDATE findings SET risk_score = {score}, scored_at = {now}, updated_at = {now} WHERE id = {id}").update()`
instead of `update!`. The existing `risk:recompute` is unchanged.

Same dataset (fingerprint `13f6431734702ac2eb99b0654ba66feb`), `risk_score`/`scored_at` reset before
every run, 3 interleaved rounds, medians:

| Engine | findings/sec (median) | time (median) | min - max findings/sec |
|---|---|---|---|
| PHP PDO | **196,574** | 0.102s | 118,856 - 201,070 |
| Rust, raw `db::query!` UPDATE | **53,850** | 0.371s | 40,034 - 53,946 |
| Rust, model `update!` | **37,360** | 0.535s | 36,857 - 37,637 |

Correctness: after all 9 runs, 20,000 rows had non-null `risk_score` and `scored_at` and 0 differed
from the formula by more than 1e-9.

**Reading it**
- Raw is about **1.44x faster than `update!`** (about 19us vs 27us per row, so `update!` costs roughly
  8us per row over a raw statement).
- PDO is still about **3.7x faster than raw Rust** (about 5us per row). So most of Rust's gap to PDO
  is not the `update!` macro.
- What the remaining ~13us per row consists of is **not measured**. Candidates: hydrating models out of
  `chunk_by_id`, and per-query async/driver overhead. A fully raw read-and-write variant would separate
  them; it was not run.
- Raw round 1 was 0.500s versus 0.371s in rounds 2 and 3 (40k vs 54k/s), so the min-max range is wide
  even though the median is stable. n=3.
- PDO round 1 (118,856/s) was also slower than rounds 2-3 (~197-201k/s); the first PDO run after
  other work looks like a warm-up effect, not verified.

**Updated standing (replaces the section 7 "what this means" claim range)**
- laravel-rust vs Eloquent: about **8.4x** (model `update!`) to about **12x** (raw update), against
  Eloquent's ~4,477/s from section 7.
- Hand-written PDO vs laravel-rust: **3.7x** (raw) to **5.3x** (model `update!`) faster.
- Same caveats as section 7: one machine, one dataset, single-writer SQLite, in-loop time only, no profiling.

## 9. Fully raw Rust variant (raw read + raw write): is it model hydration?

**Added (and nothing else):** `risk:recompute-fullraw`
(`rust-risk-engine/src/console/recompute_risk_scores_fullraw.rs`, plus a `mod` line). Same single
transaction (`db::begin()` + `scope` + `commit()`) and the same raw `UPDATE` per row as
`risk:recompute-raw`, but the read is also raw SQL: the same keyset query as the PDO script
(`WHERE id > {last_id} ORDER BY id LIMIT 500`) mapped with `db::FromRow` / `select_as`, so **no models are
hydrated**. The other commands are unchanged. Purpose: separate model-hydration cost from per-query
driver cost in the Rust per-row time.

**Run A: 4 variants, 3 interleaved rounds** (same dataset, fingerprint `13f6431734702ac2eb99b0654ba66feb`):

| Engine | findings/sec (median) | time (median) | min - max findings/sec |
|---|---|---|---|
| PHP PDO | 218,074 | 0.092s | 151,500 - 256,112 |
| Rust, fully raw (raw read + raw write) | 66,619 | 0.300s | 45,320 - 74,174 |
| Rust, raw write, model read (`chunk_by_id`) | 54,644 | 0.366s | 48,848 - 64,877 |
| Rust, model `update!` + `chunk_by_id` | 36,959 | 0.541s | 24,916 - 38,241 |

Noisy: the model variant had a 0.803s outlier (round 3), and the raw and fully-raw ranges overlap
heavily, so run A alone could not separate them.

**Run B: raw vs fully raw vs PDO, 7 interleaved rounds** (to resolve that overlap):

| Engine | findings/sec (median) | time (median) | min - max findings/sec |
|---|---|---|---|
| PHP PDO | 198,514 | 0.101s | 194,928 - 209,562 |
| Rust, fully raw | 47,664 | 0.420s | 42,130 - 53,113 |
| Rust, raw write, model read | 46,628 | 0.429s | 44,876 - 50,886 |

Correctness: every run in A and B had 20,000 non-null `risk_score`/`scored_at` rows, 0 differing from
the formula at 1e-9, and an identical input fingerprint.

**Reading it**
- **Model hydration is not the bottleneck.** With 7 rounds, fully raw (47.7k/s) and raw-write-with-model-read
  (46.6k/s) are indistinguishable (ranges overlap almost completely). Removing hydration bought nothing
  measurable.
- **PDO is still about 4.2x faster than fully raw Rust** in run B (about 3.3x in run A). Fully raw Rust
  costs about 21us per row versus about 5us for PDO. So roughly 15us per row is spent somewhere in the
  per-query path itself, not in the model layer.
- The per-query cost is **not located**. A source comment in `sqlite.rs` mentions a "worker thread", so a
  thread hop per query is a plausible cause, but that is a hypothesis; no profiling was done.
- Absolute Rust numbers drifted between runs on this machine (raw write: 53.8k/s in section 8, 54.6k in
  run A, 46.6k in run B). Quote Rust as roughly 40-55k/s and don't read much into differences below
  about 20%. PDO was steady at roughly 200k/s.

**Standing after this** (supersedes the ranges in sections 7-8)
- laravel-rust vs Eloquent (~4,477/s): about 8x (model path) to about 10-12x (raw paths).
- Hand-written PDO vs laravel-rust: about 4x faster than the best Rust variant tried, about 5x faster than
  the model path. Same caveats as section 7 (one machine, one dataset, single-writer SQLite, in-loop time only).

## 10. Where the ~15us per row goes (profiling the Rust per-row cost)

**Added:** `risk:profile` (`rust-risk-engine/src/console/profile_queries.rs`), a profiling aid that times
per-query layers inside laravel-rust. **It writes to the score columns of whatever database it points at**
(run it against a copy via `DATABASE_URL`, or recompute afterwards). Plus a standalone `sqlite-probe` crate
(kept outside the repo) using bare `rusqlite 0.43` (same version and `bundled` build as laravel-rust).
Setup: 20,000 real rows, WAL + `synchronous=NORMAL`, one transaction, same raw UPDATE as `risk:recompute-fullraw`.

### Result in one line
The in-app per-row cost (~17us) splits into **~7us that is accounted for** and **~10us that only appears when
the `risk_score` index exists in the schema, applies to *any* write, and that I could not reproduce outside
laravel-rust and could not attribute to a line of code.**

### The accounted ~7us (also the whole cost when the index is dropped)
| Layer | us/row | How measured |
|---|---|---|
| Keyset read, `select_as` (40 x 500 rows) | ~0.4-0.5 | per-phase timers in the in-app replica |
| `commit()` | ~1.1-1.8 | same |
| Per-query dispatch floor (`SELECT 1`, in a transaction) | ~2.7-2.9 | in-app; a bare worker-thread + oneshot emulation costs ~0.8-0.9, so laravel's layers add ~2 |
| SQLite write work (real data) | ~2-3 | bare rusqlite: 2.8-3.3 with index, 1.9-2.3 without (cached prepare) |
| **In-app total, index dropped** | **6.7-7.7** | controlled toggles on one file (below) |

### The unexplained ~10us (index present)
Controlled, on one copy of the shared database (same file lineage, toggling only the index with `DROP/CREATE INDEX`):

| State | in-app total us/row (median) |
|---|---|
| index present (original) | 16.2 |
| index dropped | 7.7 |
| index re-created | 17.5 |
| index dropped again | 6.7 |

Reproducible in both directions. Per-column variants (index present vs dropped), us/row:
- `SET risk_score` (indexed column): 20.2 vs 10.5
- `SET scored_at` (**non-indexed** column): 19.3 vs 7.5
- `SET risk_score = 1.0` (indexed, same key every row): 17.0 vs 7.2

(These runs were noisier than the others, with maxima up to ~33us; read the medians as approximate.)
So the extra cost is **not index maintenance** (a non-indexed-column write is just as slow); it tracks the index
*existing* and is paid per statement.

### What was ruled out (each tested)
- **SQLite itself:** bare rusqlite on the same real data costs ~3us per row including read and commit; the index
  adds only ~0.8-1us.
- **File location and layout:** bare results were identical for a file in `%TEMP%` vs `C:\laragon\www`; compacted vs
  uncompacted made no difference in-app. (An earlier apparent location effect was my own confound: my bare test
  had dropped the index on the copy I then reused as a "clean" file.)
- **Worker-thread hop pattern:** a std-mpsc + tokio-oneshot worker thread on the real data costs 3.96us with the
  index and 2.86us without.
- **Statement caching:** bare uncached `prepare` adds only ~1-1.6us (3.9-4.9us with index).
- **Model hydration** (section 9), **`f64` binding** (encoded as `Real`), **savepoints** (the only checkout
  savepoints in the crate are Postgres test-mode), **journal mode** (all files WAL), **SQLite build** (same
  `libsqlite3-sys` 0.40 `bundled`, `cache` feature on in both).

### Corrections to earlier numbers in this file
- A tight in-app loop of the same UPDATE measured only ~3.5us per row. That was misleading: it re-wrote
  byte-identical values every run, and SQLite skips the page write when the payload is unchanged. Real writes
  cost ~17us (index present).
- Section 9's "~15us per row is spent in the per-query path itself" is refined here: ~5us of it is query-path and
  SQLite cost that also exists when the index is gone; the rest is the index-dependent cost above.

### What this means
- Every Rust number in sections 4 and 7-9 was measured **with the `risk_score` index present** (the scaffold's
  migration creates it). In the profile replica, dropping it makes laravel-rust about 2.4x faster per row
  (about 17 -> 7us). I did not rerun the actual benchmark commands without the index, nor cost creating the
  index afterwards, so this is not yet a benchmark claim.
- PDO ran against the same schema (index present) at ~5us per row, so the penalty appears specific to the
  laravel-rust path, but I did not rerun PDO with the index dropped.
- To find the cause, the next step would be to vendor `laravel-rust-database` and enable rusqlite's trace/profile
  callback to list every statement executed per `UPDATE` and its duration (or use a sampling profiler). Neither
  was done.

State note: profiling had left junk scores in the shared database; they were recomputed with `risk:recompute`
and verified (20,000 rows, 0 wrong, input fingerprint unchanged, index still present).
