use laravel::model::{Faker, HasMany, HasOne, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use laravel::db::Condition;

use crate::github;
use crate::models::{Run, User};

#[model]
pub struct App {
    pub id: i64,
    pub name: String,
    pub repo: String,
    pub sha: String,
    pub version: String,
    pub deployed_at: Timestamp,
    pub github_id: Option<i64>,
    pub installation_id: Option<i64>,
    pub default_branch: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub runs: HasMany<Run>,
    #[has_one(latest_of_many, filter = Run::finished_at.is_null())]
    pub active_run: HasOne<Option<Run>>,
}

impl App {
    /// Live, people see the repositories of the installations they can see on GitHub; otherwise everyone sees the demo fleet...
    pub fn visible_to(user: Option<&User>) -> Condition {
        if !github::is_live() {
            return App::github_id.is_null();
        }

        let installations = user.map(User::installations).unwrap_or_default();

        App::github_id.is_not_null() & App::installation_id.is_in(installations)
    }

    pub fn is_on_github(&self) -> bool {
        self.github_id.is_some()
    }

    pub fn branch(&self) -> &str {
        self.default_branch.as_deref().unwrap_or("main")
    }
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

    pub fn on_github(self) -> Self {
        self.state(|app, fake| {
            app.github_id(fake.number(1000..=999_999_i64))
                .installation_id(7)
                .default_branch("main")
        })
    }
}
