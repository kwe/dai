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
            .call(crate::github::sync)
            .name("github-sync")
            .every_minute()
            .without_overlapping_for(10.minutes());
    }
}
