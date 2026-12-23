use std::time::Instant;

use laravel::console::{Console, command};
use laravel::db;

const N: i64 = 20_000;
const RUNS: usize = 7;

fn median_us(mut secs: Vec<f64>) -> (f64, f64, f64) {
    secs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let us = |s: f64| s / N as f64 * 1e6;
    (us(secs[secs.len() / 2]), us(secs[0]), us(secs[secs.len() - 1]))
}

/// Layer-by-layer per-query cost inside laravel-rust (profiling aid; modifies score columns only).
#[command("risk:profile")]
pub async fn profile_queries(console: &mut Console) -> laravel::Result<()> {
    console.info(format!(
        "tokio runtime flavor: {:?}",
        tokio::runtime::Handle::current().runtime_flavor()
    ));

    macro_rules! bench {
        ($label:expr, $in_txn:expr, $body:expr) => {{
            let mut runs = Vec::new();
            for _ in 0..RUNS {
                let t;
                if $in_txn {
                    let mut transaction = db::begin().await?;
                    t = Instant::now();
                    transaction
                        .scope(async |_| {
                            for id in 1..=N {
                                let id: i64 = id;
                                $body(id).await?;
                            }
                            Ok(())
                        })
                        .await?;
                    transaction.commit().await?;
                } else {
                    t = Instant::now();
                    for id in 1..=N {
                        let id: i64 = id;
                        $body(id).await?;
                    }
                }
                runs.push(t.elapsed().as_secs_f64());
            }
            let (m, lo, hi) = median_us(runs);
            console.info(format!("{:<66} {m:6.2} us/op  (min {lo:.2}, max {hi:.2})", $label));
        }};
    }

    let now = laravel::now();
    let now_text = "2026-12-23T00:00:00+00:00".to_string();

    bench!("A  SELECT 1, no transaction", false, async |_id: i64| {
        db::query!("SELECT 1").select().await.map(|_| ())
    });
    bench!("B  SELECT 1, inside begin()+scope()", true, async |_id: i64| {
        db::query!("SELECT 1").select().await.map(|_| ())
    });
    bench!("C  SELECT {id} (one int binding), inside scope", true, async |id: i64| {
        db::query!("SELECT {id}").select().await.map(|_| ())
    });
    bench!("D  UPDATE repeat_count=repeat_count WHERE id={id} (int bind only)", true, async |id: i64| {
        db::query!("UPDATE findings SET repeat_count = repeat_count WHERE id = {id}")
            .update()
            .await
            .map(|_| ())
    });
    bench!("E  UPDATE score(f64)+scored_at(TEXT str)+updated_at, WHERE id", true, async |id: i64| {
        let score = 1.5f64 + id as f64;
        let now_text = &now_text;
        db::query!("UPDATE findings SET risk_score = {score}, scored_at = {now_text}, updated_at = {now_text} WHERE id = {id}")
            .update()
            .await
            .map(|_| ())
    });
    bench!("F  UPDATE score(f64)+scored_at(Timestamp)+updated_at, WHERE id", true, async |id: i64| {
        let score = 1.5f64 + id as f64;
        let now = &now;
        db::query!("UPDATE findings SET risk_score = {score}, scored_at = {now}, updated_at = {now} WHERE id = {id}")
            .update()
            .await
            .map(|_| ())
    });

    // G: replica of risk:recompute-fullraw with per-phase timers (real scores, scores reset to NULL first).
    let mut totals = Vec::new();
    let (mut begins, mut reads, mut upds, mut commits) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for _ in 0..RUNS {
        db::query!("UPDATE findings SET risk_score = NULL, scored_at = NULL")
            .update()
            .await?;

        let (mut read, mut upd) = (0f64, 0f64);
        let total = Instant::now();

        let t = Instant::now();
        let mut transaction = db::begin().await?;
        begins.push(t.elapsed().as_secs_f64());

        transaction
            .scope(async |_| {
                let limit: i64 = 500;
                let mut last_id: i64 = 0;

                loop {
                    let t = Instant::now();
                    let rows = db::query!(
                        "SELECT id, severity, likelihood, days_open, repeat_count FROM findings WHERE id > {last_id} ORDER BY id LIMIT {limit}"
                    )
                    .select_as::<ProfileRow>()
                    .await?;
                    read += t.elapsed().as_secs_f64();

                    if rows.is_empty() {
                        break;
                    }

                    let now = laravel::now();
                    let t = Instant::now();
                    for row in rows {
                        let score = crate::models::Finding::compute_risk_score(
                            row.severity,
                            row.likelihood,
                            row.days_open,
                            row.repeat_count,
                        );
                        let id = row.id;

                        db::query!(
                            "UPDATE findings SET risk_score = {score}, scored_at = {now}, updated_at = {now} WHERE id = {id}"
                        )
                        .update()
                        .await?;

                        last_id = id;
                    }
                    upd += t.elapsed().as_secs_f64();
                }

                Ok(())
            })
            .await?;

        let t = Instant::now();
        transaction.commit().await?;
        commits.push(t.elapsed().as_secs_f64());

        reads.push(read);
        upds.push(upd);
        totals.push(total.elapsed().as_secs_f64());
    }
    // Bisect: preload all rows once (outside timing), then vary one thing at a time.
    let all_rows = db::query!("SELECT id, severity, likelihood, days_open, repeat_count FROM findings ORDER BY id")
        .select_as::<ProfileRow>()
        .await?;
    console.info(String::new());
    for (label, reset_first, real_scores) in [
        ("G1 preloaded rows, reset to NULL, REAL scores", true, true),
        ("G2 preloaded rows, reset to NULL, monotonic fake scores", true, false),
        ("G3 preloaded rows, NO reset (values present), REAL scores", false, true),
        ("G4 preloaded rows, NO reset, monotonic fake scores", false, false),
    ] {
        let mut runs = Vec::new();
        for _ in 0..RUNS {
            if reset_first {
                db::query!("UPDATE findings SET risk_score = NULL, scored_at = NULL")
                    .update()
                    .await?;
            }
            let t = Instant::now();
            let mut transaction = db::begin().await?;
            transaction
                .scope(async |_| {
                    let now = laravel::now();
                    for row in &all_rows {
                        let score = if real_scores {
                            crate::models::Finding::compute_risk_score(
                                row.severity,
                                row.likelihood,
                                row.days_open,
                                row.repeat_count,
                            )
                        } else {
                            1.5f64 + row.id as f64
                        };
                        let id = row.id;
                        db::query!(
                            "UPDATE findings SET risk_score = {score}, scored_at = {now}, updated_at = {now} WHERE id = {id}"
                        )
                        .update()
                        .await?;
                    }
                    Ok(())
                })
                .await?;
            transaction.commit().await?;
            runs.push(t.elapsed().as_secs_f64());
        }
        let (m, lo, hi) = median_us(runs);
        console.info(format!("{label:<62} {m:6.2} us/row  (min {lo:.2}, max {hi:.2})"));
    }

    // H: which column write is expensive? (reset to NULL first; one real change per row)
    for (label, which) in [
        ("H1 SET risk_score only (indexed column)", 1),
        ("H2 SET scored_at only (non-indexed column)", 2),
        ("H3 SET risk_score = constant 1.0 (indexed, same key)", 3),
    ] {
        let mut runs = Vec::new();
        for _ in 0..RUNS {
            db::query!("UPDATE findings SET risk_score = NULL, scored_at = NULL")
                .update()
                .await?;
            let t = Instant::now();
            let mut transaction = db::begin().await?;
            transaction
                .scope(async |_| {
                    let now = laravel::now();
                    for row in &all_rows {
                        let id = row.id;
                        match which {
                            1 => {
                                let score = crate::models::Finding::compute_risk_score(
                                    row.severity,
                                    row.likelihood,
                                    row.days_open,
                                    row.repeat_count,
                                );
                                db::query!("UPDATE findings SET risk_score = {score} WHERE id = {id}")
                                    .update()
                                    .await?;
                            }
                            2 => {
                                db::query!("UPDATE findings SET scored_at = {now} WHERE id = {id}")
                                    .update()
                                    .await?;
                            }
                            _ => {
                                let score = 1.0f64;
                                db::query!("UPDATE findings SET risk_score = {score} WHERE id = {id}")
                                    .update()
                                    .await?;
                            }
                        }
                    }
                    Ok(())
                })
                .await?;
            transaction.commit().await?;
            runs.push(t.elapsed().as_secs_f64());
        }
        let (m, lo, hi) = median_us(runs);
        console.info(format!("{label:<62} {m:6.2} us/row  (min {lo:.2}, max {hi:.2})"));
    }

    console.info(String::new());
    console.info("G  replica of risk:recompute-fullraw, per-phase (us per row, median of runs):".to_string());
    for (name, v) in [
        ("   begin()", begins),
        ("   read (40 keyset SELECTs of 500 rows, select_as)", reads),
        ("   update (raw UPDATE per row, incl. score compute)", upds),
        ("   commit()", commits),
        ("   TOTAL", totals),
    ] {
        let (m, lo, hi) = median_us(v);
        console.info(format!("{name:<58} {m:7.2} us/row  (min {lo:.2}, max {hi:.2})"));
    }

    Ok(())
}

#[derive(db::FromRow)]
struct ProfileRow {
    id: i64,
    severity: i32,
    likelihood: i32,
    days_open: i32,
    repeat_count: i32,
}
