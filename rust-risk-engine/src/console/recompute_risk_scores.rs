use std::time::Instant;

use laravel::console::{Console, command};
use laravel::db;
use laravel::model::update;
use laravel::stream::TryStreamExt;

use crate::models::Finding;

#[command("risk:recompute")]
pub async fn recompute_risk_scores(console: &mut Console) -> laravel::Result<()> {
    let started = Instant::now();
    let mut processed: u64 = 0;

    let mut transaction = db::begin().await?;

    // `scope` makes queries that don't go through `transaction` (chunk_by_id,
    // update!) join it; a bare `begin()` alone would leave them outside.
    transaction
        .scope(async |_| {
            let mut pages = Finding::query().chunk_by_id(500);

            while let Some(findings) = pages.try_next().await? {
                for mut finding in findings {
                    let score = Finding::compute_risk_score(
                        finding.severity,
                        finding.likelihood,
                        finding.days_open,
                        finding.repeat_count,
                    );

                    update!(finding {
                        risk_score: score,
                        scored_at: laravel::now(),
                    })
                    .await?;

                    processed += 1;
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
