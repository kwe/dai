use laravel::db::Transaction;
pub async fn migrate(tx:&mut Transaction<'_>)->laravel::Result<()> {
    tx.schema().alter("apps", |table| {table.jsonb("snapshot").nullable();}).await
}
