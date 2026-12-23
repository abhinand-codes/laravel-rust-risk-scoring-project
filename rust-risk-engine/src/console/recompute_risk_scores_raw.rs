use std::time::Instant;

use laravel::console::{Console, command};
use laravel::db;
use laravel::stream::TryStreamExt;

use crate::models::Finding;

/// Same as risk:recompute (chunk_by_id read, one transaction), but the per-row write
/// is a raw `db::query!` UPDATE instead of the model's `update!`.
#[command("risk:recompute-raw")]
pub async fn recompute_risk_scores_raw(console: &mut Console) -> laravel::Result<()> {
    let started = Instant::now();
    let mut processed: u64 = 0;

    let mut transaction = db::begin().await?;

    transaction
        .scope(async |_| {
            let mut pages = Finding::query().chunk_by_id(500);

            while let Some(findings) = pages.try_next().await? {
                let now = laravel::now();

                for finding in findings {
                    let score = Finding::compute_risk_score(
                        finding.severity,
                        finding.likelihood,
                        finding.days_open,
                        finding.repeat_count,
                    );
                    let id = finding.id;

                    db::query!(
                        "UPDATE findings SET risk_score = {score}, scored_at = {now}, updated_at = {now} WHERE id = {id}"
                    )
                    .update()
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
