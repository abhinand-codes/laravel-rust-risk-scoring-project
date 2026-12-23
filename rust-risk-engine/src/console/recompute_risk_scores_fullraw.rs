use std::time::Instant;

use laravel::console::{Console, command};
use laravel::db;

use crate::models::Finding;

#[derive(db::FromRow)]
struct Row {
    id: i64,
    severity: i32,
    likelihood: i32,
    days_open: i32,
    repeat_count: i32,
}

/// Same as risk:recompute-raw (one transaction, raw UPDATE per row), but the read is also raw
/// SQL (same keyset query as php-risk-cron/recompute.php) instead of model `chunk_by_id`, so no
/// models are hydrated at all.
#[command("risk:recompute-fullraw")]
pub async fn recompute_risk_scores_fullraw(console: &mut Console) -> laravel::Result<()> {
    let started = Instant::now();
    let mut processed: u64 = 0;

    let mut transaction = db::begin().await?;

    transaction
        .scope(async |_| {
            let limit: i64 = 500;
            let mut last_id: i64 = 0;

            loop {
                let rows = db::query!(
                    "SELECT id, severity, likelihood, days_open, repeat_count FROM findings WHERE id > {last_id} ORDER BY id LIMIT {limit}"
                )
                .select_as::<Row>()
                .await?;

                if rows.is_empty() {
                    break;
                }

                let now = laravel::now();

                for row in rows {
                    let score = Finding::compute_risk_score(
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

                    processed += 1;
                    last_id = id;
                }
            }

            Ok(())
        })
        .await?;

    transaction.commit().await?;

    let elapsed = started.elapsed();

    console.success(format!(
        "Recomputed risk scores for {processed} findings in {:.3}s ({:.1} findings/sec).",
        elapsed.as_secs_f64(),
        processed as f64 / elapsed.as_secs_f64().max(0.000_001),
    ));

    Ok(())
}
