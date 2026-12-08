use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);

    let sqlite_url = env.get::<String>("DATABASE_URL").unwrap_or_else(|| {
        "sqlite://storage/app/database.sqlite?mode=rwc&journal_mode=wal&synchronous=normal&busy_timeout=5000".to_owned()
    });

    database
        .add_connection("sqlite", ConnectionConfig::new(sqlite_url).max_connections(5))
        .apply_env(env);

    database
}
