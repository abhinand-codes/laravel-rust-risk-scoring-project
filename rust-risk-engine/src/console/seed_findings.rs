use laravel::console::{Console, command};
use laravel::db;
use laravel::model::row;

use crate::models::Finding;

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(2654435761).wrapping_add(1))
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn range(&mut self, low: i32, high_inclusive: i32) -> i32 {
        let span = (high_inclusive - low + 1) as u64;
        low + (self.next() % span) as i32
    }
}

#[command("findings:seed")]
pub async fn seed_findings(
    #[arg(long, default_value_t = 20_000)]
    count: u32,
    console: &mut Console,
) -> laravel::Result<()> {
    console.info(format!("Clearing existing findings..."));
    db::table("findings").truncate().await?;

    const BATCH: u32 = 1000;
    let mut rng = Rng::new(42);
    let mut remaining = count;
    let mut inserted_total: u64 = 0;

    while remaining > 0 {
        let batch_size = remaining.min(BATCH);

        let rows: Vec<_> = (0..batch_size)
            .map(|i| {
                let severity = rng.range(1, 5);
                let likelihood = rng.range(1, 5);
                let days_open = rng.range(0, 400);
                let repeat_count = rng.range(0, 6);

                row!(Finding {
                    title: format!("Finding #{}", inserted_total + i as u64 + 1),
                    severity: severity,
                    likelihood: likelihood,
                    days_open: days_open,
                    repeat_count: repeat_count,
                })
            })
            .collect();

        let result = Finding::insert(rows).await?;
        inserted_total += result as u64;
        remaining -= batch_size;
    }

    console.success(format!("Seeded {inserted_total} findings."));

    Ok(())
}
