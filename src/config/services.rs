use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

/// The GitHub App that reads repositories and starts workflows, and signs people in.
#[derive(Clone, Section)]
pub struct GitHub {
    #[env("GITHUB_WEBHOOK_SECRET")]
    pub webhook_secret: Option<String>,
    #[env("DAI_HEALTH_SECRET")]
    pub health_secret: Option<String>,

    #[env("GITHUB_APP_ID")]
    pub app_id: Option<String>,

    /// The app's private key in PEM form; `\n` escapes are allowed so it fits on one line.
    #[env("GITHUB_APP_PRIVATE_KEY")]
    pub private_key: Option<String>,

    /// A path to the app's private key file, used when `GITHUB_APP_PRIVATE_KEY` is not set.
    #[env("GITHUB_APP_PRIVATE_KEY_PATH")]
    pub private_key_path: Option<String>,

    #[env("GITHUB_CLIENT_ID")]
    pub client_id: Option<String>,

    #[env("GITHUB_CLIENT_SECRET")]
    pub client_secret: Option<String>,

    /// The workflow a patch run dispatches.
    #[env("GITHUB_PATCH_WORKFLOW", default = "patch.yml")]
    pub patch_workflow: String,

    /// The workflow a deploy or redeploy run dispatches.
    #[env("GITHUB_DEPLOY_WORKFLOW", default = "deploy.yml")]
    pub deploy_workflow: String,

    /// The deployment environment whose latest deployment says what is live.
    #[env("GITHUB_PRODUCTION_ENVIRONMENT", default = "production")]
    pub production_environment: String,
}

impl GitHub {
    /// Live mode needs the app's own credentials and its client credentials, so nobody reaches live repositories without signing in...
    pub fn is_live(&self) -> bool {
        self.app_id.is_some()
            && (self.private_key.is_some() || self.private_key_path.is_some())
            && self.client_id.is_some()
            && self.client_secret.is_some()
    }
}
