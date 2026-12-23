use laravel::model::model;
use laravel::time::Timestamp;

/// A compliance / non-conformity finding awaiting a risk score.
#[model]
pub struct Finding {
    pub id: i64,
    pub title: String,
    pub severity: i32,
    pub likelihood: i32,
    pub days_open: i32,
    pub repeat_count: i32,
    pub risk_score: Option<f64>,
    pub scored_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Finding {
    pub fn compute_risk_score(severity: i32, likelihood: i32, days_open: i32, repeat_count: i32) -> f64 {
        let time_factor = (days_open as f64 / 30.0).min(5.0);

        severity as f64 * 3.0 + likelihood as f64 * 2.5 + time_factor * 2.0 + repeat_count as f64 * 1.5
    }
}
