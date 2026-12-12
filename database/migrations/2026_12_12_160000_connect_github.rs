use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("apps", |table| {
            table.big_integer("github_id").nullable().unique();
            table.big_integer("installation_id").nullable();
            table.string("default_branch").nullable();
        })
        .await?;

    // GitHub numbers runs per workflow, so two workflows of one repo share run numbers...
    tx.schema()
        .alter("runs", |table| {
            table.drop_unique(["app_id", "number"]);
            table.big_integer("github_run_id").nullable().unique();
            table.string("url").nullable();
            table.string("job").nullable();
            table.string("step_name").nullable();
        })
        .await?;

    tx.schema()
        .alter("users", |table| {
            table.string("password").nullable().change();
            table.string("provider").nullable();
            table.string("provider_id").nullable();
            table.string("avatar_url").nullable();

            table.unique(["provider", "provider_id"]);
        })
        .await
}
