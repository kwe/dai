use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // GitHub's refusals can run past 255 characters...
    tx.schema()
        .alter("runs", |table| {
            table.text("rerun_refusal").nullable();
            table.big_integer("run_attempt").nullable();
        })
        .await
}
