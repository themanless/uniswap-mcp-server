use ethers::{
    types::{Address, U256, TransactionRequest, Bytes},
    abi::{Abi, Token, AbiEncode, Detokenize, encode, Tokenizable},
};
use ethers::contract::Contract;
use chrono;
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::str::FromStr;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum UniswapError {
    #[error("Simulation error: {0}")]
    Simulation(String),
    #[error("Invalid token: {0}")]
    InvalidToken(String),
    #[error("Insufficient liquidity: {0}")]
    InsufficientLiquidity(String),
}

pub struct UniswapSimulator {
    // 用于价格查询的已知代币地址
    pub(crate) known_tokens: HashMap<String, Address>,
}

impl UniswapSimulator {
    pub fn new() -> Self {
        let mut known_tokens = HashMap::new();
        // 添加一些常见代币
        known_tokens.insert(
            "WETH".to_string(),
            "0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2".parse().unwrap(),
        );
        known_tokens.insert(
            "USDC".to_string(),
            "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48".parse().unwrap(),
        );
        known_tokens.insert(
            "USDT".to_string(),
            "0xdAC17F958D2ee523a2206206994597C13D831ec7".parse().unwrap(),
        );

        Self { known_tokens }
    }

    pub async fn get_token_price(
        &self,
        token_address: &str,
        base_token: &str, // 通常是 "ETH" 或 "USDC"
    ) -> Result<Decimal, UniswapError> {
        // 这里应该实现真实的 Uniswap 价格查询逻辑
        // 现在返回模拟数据
        match (token_address, base_token) {
            ("WETH", "USDC") => Ok(Decimal::from(3500)), // 假设 1 ETH = 3500 USDC
            ("USDC", "ETH") => Ok(Decimal::from_str("0.0002857").unwrap()), // 1 USDC = 0.0002857 ETH
            _ => Err(UniswapError::InvalidToken(format!("Unknown token pair: {}/{}", token_address, base_token))),
        }
    }

    pub async fn simulate_swap(
        &self,
        from_token: &str,
        to_token: &str,
        amount_in: Decimal,
        slippage_tolerance: Decimal, // 例如 0.01 表示 1%
    ) -> Result<SwapSimulationResult, UniswapError> {
        // 模拟交易执行
        let amount_out = self.calculate_swap_output(from_token, to_token, amount_in).await?;
        let min_amount_out = amount_out * (Decimal::from(1) - slippage_tolerance);

        let gas_estimate = U256::from(150000); // 估计的 gas 限制
        let gas_price = U256::from(20_000_000_000u64); // 20 Gwei

        Ok(SwapSimulationResult {
            amount_in,
            amount_out,
            min_amount_out,
            gas_estimate,
            gas_cost_eth: Self::calculate_gas_cost(gas_estimate, gas_price),
            price_impact: Decimal::from(0), // 简化处理
        })
    }

    async fn calculate_swap_output(
        &self,
        from_token: &str,
        to_token: &str,
        amount_in: Decimal,
    ) -> Result<Decimal, UniswapError> {
        // 简化的恒定乘积公式实现
        let price = self.get_token_price(from_token, to_token).await?;
        Ok(amount_in * price)
    }

    fn calculate_gas_cost(gas_estimate: U256, gas_price: U256) -> Decimal {
        let gas_cost_wei = gas_estimate * gas_price;
        Decimal::from_str(&gas_cost_wei.to_string()).unwrap_or_default() / Decimal::from(1_000_000_000_000_000_000u64)
    }

    pub fn build_swap_transaction(
        &self,
        from_token: Address,
        to_token: Address,
        amount_in: U256,
        min_amount_out: U256,
        recipient: Address,
        deadline: Option<u64>,
    ) -> Result<TransactionRequest, UniswapError> {
        // Uniswap V2 Router 地址
        let router_address: Address = "0x7a250d5630B4cF539739dF2C5dAcb4c659F2488D"
            .parse()
            .map_err(|_| UniswapError::Simulation("Invalid router address".to_string()))?;

        // 构建交易路径
        let path = vec![from_token, to_token];

        // 设置截止时间
        let deadline_value = deadline.unwrap_or_else(|| (chrono::Utc::now().timestamp() as u64) + 1200); // 20分钟后

        // 编码 swapExactTokensForTokens 函数调用
        let function_selector = [0x38, 0xed, 0x17, 0x39]; // swapExactTokensForTokens 函数选择器

        // 构建参数
        let tokens = vec![
            Token::Uint(amount_in),
            Token::Uint(min_amount_out),
            Token::Array(path.into_iter().map(Token::Address).collect()),
            Token::Address(recipient),
            Token::Uint(U256::from(deadline_value)),
        ];

        // 编码函数调用数据
        let mut data = function_selector.to_vec();
        data.extend_from_slice(&encode(&tokens));

        Ok(TransactionRequest::new()
            .to(router_address)
            .data(Bytes::from(data)))
    }
}

#[derive(Debug)]
pub struct SwapSimulationResult {
    pub amount_in: Decimal,
    pub amount_out: Decimal,
    pub min_amount_out: Decimal,
    pub gas_estimate: U256,
    pub gas_cost_eth: Decimal,
    pub price_impact: Decimal,
}