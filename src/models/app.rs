use laravel::model::{Faker, HasMany, HasOne, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::Run;

#[model]
pub struct App {
    pub id: i64,
    pub name: String,
    pub repo: String,
    pub sha: String,
    pub version: String,
    pub deployed_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub runs: HasMany<Run>,
    #[has_one(latest_of_many, filter = Run::finished_at.is_null())]
    pub active_run: HasOne<Option<Run>>,
}

#[factory(App)]
pub struct AppFactory;

impl AppFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<App> {
        let name = fake.unique().slug();

        create!(App {
            repo: format!("olympus/{name}"),
            name,
            sha: "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678",
            version: "1.4.2",
            deployed_at: laravel::now(),
        })
    }
}
