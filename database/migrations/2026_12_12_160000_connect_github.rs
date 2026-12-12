use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Repositories in different accounts may share a name; the GitHub id and full name tell them apart...
    tx.schema()
        .alter("apps", |table| {
            table.drop_unique(["name"]);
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
            table.jsonb("repository_ids").nullable();
            table.jsonb("writable_repository_ids").nullable();

            table.unique(["provider", "provider_id"]);
        })
        .await
}
