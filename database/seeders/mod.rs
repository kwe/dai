use laravel::db::seeder;
use laravel::model::create;

use crate::models::User;

mod fleet;

pub use fleet::fleet;

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    create!(User::factory() {
        name: "Test User",
        email: "test@example.com",
    })
    .await?;

    fleet().await?;

    Ok(())
}
