use std::env;
use std::net::SocketAddr;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("Environment variable error: {0}")]
    EnvVar(#[from] env::VarError),
    #[error("Invalid configuration: {0}")]
    InvalidConfig(String),
}

#[derive(Debug, Clone)]
pub struct Config {
    pub rpc_url: String,
    pub chain_id: u64,
    pub server_addr: SocketAddr,
    pub private_key: Option<String>,
    pub etherscan_api_key: Option<String>,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let rpc_url = env::var("ETH_RPC_URL")
            .unwrap_or_else(|_| "https://ethereum-rpc.publicnode.com".to_string());


        let chain_id = env::var("CHAIN_ID")
            .unwrap_or_else(|_| "1".to_string())
            .parse()
            .map_err(|_| ConfigError::InvalidConfig("Invalid CHAIN_ID".to_string()))?;

        let server_addr: SocketAddr = env::var("SERVER_ADDR")
            .unwrap_or_else(|_| "127.0.0.1:3000".to_string())
            .parse()
            .map_err(|_| ConfigError::InvalidConfig("Invalid SERVER_ADDR".to_string()))?;

        let private_key = env::var("PRIVATE_KEY").ok();
        let etherscan_api_key = env::var("ETHERSCAN_API_KEY").ok();

        Ok(Self {
            rpc_url,
            chain_id,
            server_addr,
            private_key,
            etherscan_api_key,
        })
    }
}