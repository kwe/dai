use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("apps", |table| {
            table.id();
            table.string("name").unique();
            table.string("repo").unique();
            table.string("sha").length(40);
            table.string("version");
            table.timestamp("deployed_at");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("runs", |table| {
            table.id();
            table.foreign_id("app_id").constrained().cascade_on_delete();
            table.big_integer("number");
            table.string("kind");
            table.string("status");
            table.string("target");
            table.string("git_ref");
            table.small_integer("stage");
            table.small_integer("step");
            table.string("from_version");
            table.string("to_version");
            table.string("reason");
            table.text("note");
            table.boolean("auto_retry");
            table.boolean("auto_merge");
            table.boolean("requires_approval");
            table.timestamp("started_at");
            table.timestamp("finished_at").nullable();
            table.timestamps();

            table.unique(["app_id", "number"]);
            table.index(["app_id", "finished_at"]);
        })
        .await
}
