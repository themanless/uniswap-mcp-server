use ethers::{
    providers::{Http, Provider},
    types::{Address, U256, H160},
    abi::Tokenize,
};
use rust_decimal::Decimal;
use std::str::FromStr;
use ethers_core::types::transaction::eip2718::TypedTransaction;
use ethers_providers::Middleware;
use thiserror::Error;
use async_trait::async_trait;
use crate::mcp_server::EthereumOperations;

#[derive(Debug, Error)]
pub enum EthereumError {
    #[error("Provider error: {0}")]
    Provider(String),
    #[error("Invalid address: {0}")]
    InvalidAddress(String),
    #[error("Contract call error: {0}")]
    ContractCall(String),
}

pub struct EthereumClient {
    provider: Provider<Http>,
}

impl EthereumClient {
    pub fn new(rpc_url: &str) -> Result<Self, EthereumError> {
        let provider = Provider::<Http>::try_from(rpc_url)
            .map_err(|e| EthereumError::Provider(e.to_string()))?;
        Ok(Self { provider })
    }

    pub async fn get_eth_balance(&self, address: &str) -> Result<Decimal, EthereumError> {
        let address = Self::parse_address(address)?;
        let balance = self.provider
            .get_balance(address, None)
            .await
            .map_err(|e| EthereumError::Provider(e.to_string()))?;

        Ok(Self::wei_to_ether(balance))
    }

    pub async fn get_erc20_balance(
        &self,
        token_address: &str,
        wallet_address: &str
    ) -> Result<(Decimal, u8), EthereumError> {
        let token_address = Self::parse_address(token_address)?;
        let wallet_address = Self::parse_address(wallet_address)?;

        // ERC20 balanceOf call would be implemented here
        // For now, return a placeholder
        Ok((Decimal::from(0), 18))
    }

    pub async fn get_gas_price(&self) -> Result<U256, EthereumError> {
        self.provider
            .get_gas_price()
            .await
            .map_err(|e| EthereumError::Provider(e.to_string()))
    }

    pub async fn estimate_gas(&self, tx: &ethers::types::TransactionRequest) -> Result<U256, EthereumError> {
        let typed_tx = TypedTransaction::Legacy(tx.clone());
        self.provider
            .estimate_gas(&typed_tx, None)
            .await
            .map_err(|e| EthereumError::Provider(e.to_string()))
    }

    pub async fn call(&self, tx: &ethers::types::TransactionRequest, block: Option<ethers::types::BlockId>) -> Result<ethers::types::Bytes, EthereumError> {
        let typed_tx = TypedTransaction::Legacy(tx.clone());
        self.provider
            .call(&typed_tx, block)
            .await
            .map_err(|e| EthereumError::Provider(e.to_string()))
    }


    fn parse_address(address: &str) -> Result<Address, EthereumError> {
        if address.starts_with("0x") {
            H160::from_str(address)
                .map_err(|e| EthereumError::InvalidAddress(e.to_string()))
        } else {
            Err(EthereumError::InvalidAddress("Address must start with 0x".to_string()))
        }
    }

    fn wei_to_ether(wei: U256) -> Decimal {
        let wei_str = wei.to_string();
        Decimal::from_str(&wei_str).unwrap_or_default() / Decimal::from(1_000_000_000_000_000_000u64)
    }
}

#[async_trait]
impl EthereumOperations for EthereumClient {
    async fn get_eth_balance(&self, address: &str) -> Result<Decimal, EthereumError> {
        self.get_eth_balance(address).await
    }

    async fn get_erc20_balance(&self, token_address: &str, wallet_address: &str) -> Result<(Decimal, u8), EthereumError> {
        self.get_erc20_balance(token_address, wallet_address).await
    }

    async fn get_gas_price(&self) -> Result<U256, EthereumError> {
        self.get_gas_price().await
    }
    async fn estimate_gas(&self, tx: &ethers::types::TransactionRequest) -> Result<U256, EthereumError> {
        self.estimate_gas(tx).await
    }
    async fn call(&self, tx: &ethers::types::TransactionRequest, block: Option<ethers::types::BlockId>) -> Result<ethers::types::Bytes, EthereumError> {
        self.call(tx, block).await
    }
}