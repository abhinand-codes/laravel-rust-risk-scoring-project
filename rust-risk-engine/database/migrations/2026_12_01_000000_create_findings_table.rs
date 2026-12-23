use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("findings", |table| {
            table.id();
            table.string("title");
            // 1-5 scale: how bad is the finding if it stays unresolved.
            table.integer("severity");
            // 1-5 scale: how likely it is to recur / be exploited.
            table.integer("likelihood");
            // How long the finding has been open, in days.
            table.integer("days_open");
            // How many times this type of finding has recurred before.
            table.integer("repeat_count");
            // Computed composite risk score. Null until a scoring run touches it.
            table.double("risk_score").nullable();
            table.timestamp("scored_at").nullable();
            table.timestamps();

            table.index(["risk_score"]);
        })
        .await
}
