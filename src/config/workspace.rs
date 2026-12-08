use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Workspace {
    #[env("AUTO_LOGIN_LOCAL_USER")]
    pub auto_login_local_user: Option<bool>,

    #[env("TRUSTED_HOSTS", separator = ",")]
    pub trusted_hosts: Vec<String>,
}

impl Workspace {
    pub fn should_auto_login(&self, is_local: bool) -> bool {
        self.auto_login_local_user.unwrap_or(is_local)
    }

    pub fn normalized_trusted_hosts(&self) -> Vec<String> {
        self.trusted_hosts
            .iter()
            .map(|host| host.trim())
            .filter(|host| !host.is_empty())
            .map(str::to_owned)
            .collect()
    }
}
