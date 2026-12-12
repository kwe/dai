use laravel::db::Transaction;
pub async fn migrate(tx:&mut Transaction<'_>)->laravel::Result<()>{
    tx.schema().create("rollouts",|t|{
        t.id();
        t.big_integer("operator_id");
        t.string("state");
        t.jsonb("plan");
        t.timestamps();
        t.index(["state","id"]);
    }).await?;
    tx.schema().create("dispatches",|t|{
        t.id();
        t.big_integer("app_id");
        t.string("repo");
        t.string("actor");
        t.string("state");
        t.big_integer("rollout_id").nullable();
        t.big_integer("run_id").nullable();
        t.big_integer("replaces").nullable();
        t.jsonb("options");
        t.timestamps();
        t.index(["app_id","id"]);
    }).await
}
