//! `hydra-push [config.toml]`: the push relay, run on the author's server
//! behind nginx. See the crate's own docs for what it does.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use hydra_push::apns::Apple;
use hydra_push::config::{self, Config};
use hydra_push::desktops::Desktops;
use hydra_push::jwt::Tokens;
use hydra_push::serve::{self, Relay};

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("[hydra-push] {why}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let path = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from(config::DEFAULT), PathBuf::from);
    let config = Config::read(&path)?;
    let pem = std::fs::read_to_string(&config.key_file)
        .map_err(|why| format!("{}: {why}", config.key_file.display()))?;
    let tokens = Tokens::new(&pem, &config.key_id, &config.team_id)?;
    let desktops = Desktops::open(&config.state)?;
    let relay = Relay::new(Apple::new()?, &config.topic, tokens, desktops);
    serve::run(Arc::new(relay), config.listen).await
}
