use laravel::console::{Console, command};

use crate::github;

/// Mirror the repositories the GitHub App is installed on, with their deployments and runs in flight...
#[command("github:sync")]
pub async fn sync(console: &mut Console) -> laravel::Result<u8> {
    if !github::is_live() {
        console.error("The GitHub App is not configured, so the dashboard shows demo data. See README.md.");
        return Ok(1);
    }

    github::sync().await?;
    console.info("Synced with GitHub.");

    Ok(0)
}
