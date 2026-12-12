mod github;
mod inspire;

use laravel::config::Config;
use laravel::prelude::*;
use laravel::schedule::{self, Schedule};

use crate::config::services::GitHub;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule, config: &Config) {
    schedule.command("inspire").hourly();

    if config.section::<GitHub>().is_live() {
        schedule
            .call(sync_and_advance)
            .name("github-sync")
            .every_minute()
            .without_overlapping_for(10.minutes());
    }
}

async fn sync_and_advance() -> laravel::Result<()> {
    crate::github::sync().await?;
    crate::actions::rollouts::advance().await
}
