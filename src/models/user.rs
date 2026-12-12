use laravel::auth::social::Provider;
use laravel::auth::{Authenticatable, RememberToken};
use laravel::db::Json;
use laravel::hash::PasswordHash;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: Option<PasswordHash>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub provider: Option<Provider>,
    pub provider_id: Option<String>,
    pub avatar_url: Option<String>,
    /// The GitHub ids of the repositories this person could see when they signed in.
    pub repository_ids: Option<Json<Vec<i64>>>,
    /// The ones of those they could push to, and so start and cancel runs for.
    pub writable_repository_ids: Option<Json<Vec<i64>>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl User {
    pub fn repositories(&self) -> &[i64] {
        self.repository_ids.as_ref().map_or(&[], |ids| ids.as_slice())
    }

    pub fn writable_repositories(&self) -> &[i64] {
        self.writable_repository_ids.as_ref().map_or(&[], |ids| ids.as_slice())
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}
