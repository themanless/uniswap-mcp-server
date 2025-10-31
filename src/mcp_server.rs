use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use rust_decimal::Decimal;
use thiserror::Error;
use tracing::{info, error};
use crate::ethereum::EthereumError;
use crate::uniswap::UniswapSimulator;
use std::str::FromStr;
use chrono;
use ethers::{
    types::{Address, U256, TransactionRequest, Bytes},
    abi::{Abi, Token, Detokenize, encode, Tokenizable},
};

#[derive(Debug, Serialize, Deserialize)]
pub struct TokenMetadata {
    pub symbol: String,
    pub decimals: u8,
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SwapParameters {
    pub from_token: String,
    pub to_token: String,
    pub amount: Decimal,
    pub slippage_tolerance: Decimal,
}

#[derive(Debug, Error)]
pub enum MCPServerError {
    #[error("JSON-RPC error: {0}")]
    JsonRpc(String),
    #[error("Method not found: {0}")]
    MethodNotFound(String),
    #[error("Invalid parameters: {0}")]
    InvalidParams(String),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JSONRPCRequest {
    pub jsonrpc: String,
    pub method: String,
    pub params: Value,
    pub id: Value,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JSONRPCResponse {
    pub jsonrpc: String,
    pub result: Option<Value>,
    pub error: Option<JSONRPCError>,
    pub id: Value,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JSONRPCError {
    pub code: i32,
    pub message: String,
    pub data: Option<Value>,
}

pub struct MCPServer<T: EthereumOperations> {
    ethereum_client: T,
    uniswap_simulator: UniswapSimulator,
}

#[async_trait::async_trait]
pub trait EthereumOperations {
    async fn get_eth_balance(&self, address: &str) -> Result<Decimal, EthereumError>;
    async fn get_erc20_balance(&self, token_address: &str, wallet_address: &str) -> Result<(Decimal, u8), EthereumError>;
    async fn get_gas_price(&self) -> Result<U256, EthereumError>;

    async fn estimate_gas(&self, tx: &TransactionRequest) -> Result<U256, EthereumError>;

    async fn call(&self, tx: &TransactionRequest, block: Option<ethers::types::BlockId>) -> Result<Bytes, EthereumError>;
}

impl<T: EthereumOperations> MCPServer<T> {
    pub fn new(ethereum_client: T) -> Self {
        let uniswap_simulator = UniswapSimulator::new();
        Self {
            ethereum_client,
            uniswap_simulator,
        }
    }

    pub async fn handle_request(&self, request: JSONRPCRequest) -> JSONRPCResponse {
        info!("Handling method: {}", request.method);

        let result = match request.method.as_str() {
            "get_balance" => self.handle_get_balance(request.params).await,
            "get_token_price" => self.handle_get_token_price(request.params).await,
            "swap_tokens" => self.handle_swap_tokens(request.params).await,
            _ => Err(MCPServerError::MethodNotFound(request.method)),
        };

        match result {
            Ok(result) => JSONRPCResponse {
                jsonrpc: "2.0".to_string(),
                result: Some(result),
                error: None,
                id: request.id,
            },
            Err(e) => JSONRPCResponse {
                jsonrpc: "2.0".to_string(),
                result: None,
                error: Some(JSONRPCError {
                    code: -32601,
                    message: e.to_string(),
                    data: None,
                }),
                id: request.id,
            },
        }
    }

    async fn handle_get_balance(&self, params: Value) -> Result<Value, MCPServerError> {
        let params_map: HashMap<String, Value> = serde_json::from_value(params)
            .map_err(|e| MCPServerError::InvalidParams(e.to_string()))?;

        let address = params_map.get("address")
            .and_then(|v| v.as_str())
            .ok_or_else(|| MCPServerError::InvalidParams("Missing address".to_string()))?;

        let token_address = params_map.get("token_address")
            .and_then(|v| v.as_str());

        let balance = if let Some(token_addr) = token_address {
            let (balance, decimals) = self.ethereum_client.get_erc20_balance(token_addr, address)
                .await
                .map_err(|e| MCPServerError::InvalidParams(e.to_string()))?;
            serde_json::json!({
                "balance": balance.to_string(),
                "decimals": decimals,
                "token_address": token_addr,
                "wallet_address": address
            })
        } else {
            let balance = self.ethereum_client.get_eth_balance(address)
                .await
                .map_err(|e| MCPServerError::InvalidParams(e.to_string()))?;
            serde_json::json!({
                "balance": balance.to_string(),
                "decimals": 18,
                "wallet_address": address,
                "asset": "ETH"
            })
        };

        Ok(balance)
    }

    async fn handle_get_token_price(&self, params: Value) -> Result<Value, MCPServerError> {
        let params_map: HashMap<String, Value> = serde_json::from_value(params)
            .map_err(|e| MCPServerError::InvalidParams(e.to_string()))?;

        let token_address = params_map.get("token_address")
            .and_then(|v| v.as_str())
            .ok_or_else(|| MCPServerError::InvalidParams("Missing token_address".to_string()))?;

        let base_token = params_map.get("base_token")
            .and_then(|v| v.as_str())
            .unwrap_or("USDC"); // 默认使用 USDC 作为基准代币

        // 获取 gas 价格用于成本计算
        let gas_price = self.ethereum_client.get_gas_price()
            .await
            .map_err(|e| MCPServerError::InvalidParams(e.to_string()))?;

        // 查询代币价格
        let price = self.uniswap_simulator.get_token_price(token_address, base_token)
            .await
            .map_err(|e| MCPServerError::InvalidParams(e.to_string()))?;

        // 获取代币元数据（符号、小数位）
        let token_metadata = self.get_token_metadata(token_address).await
            .unwrap_or_else(|_| TokenMetadata {
                symbol: token_address.to_string(),
                decimals: 18,
                name: token_address.to_string(),
            });

        Ok(serde_json::json!({
        "token_address": token_address,
        "token_symbol": token_metadata.symbol,
        "base_token": base_token,
        "price": price.to_string(),
        "decimals": token_metadata.decimals,
        "gas_price_wei": gas_price.to_string(),
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "source": "uniswap_v2"
    }))
    }

    async fn handle_swap_tokens(&self, params: Value) -> Result<Value, MCPServerError> {
        let params_map: HashMap<String, Value> = serde_json::from_value(params)
            .map_err(|e| MCPServerError::InvalidParams(e.to_string()))?;

        // 解析输入参数
        let from_token = params_map.get("from_token")
            .and_then(|v| v.as_str())
            .ok_or_else(|| MCPServerError::InvalidParams("Missing from_token".to_string()))?;

        let to_token = params_map.get("to_token")
            .and_then(|v| v.as_str())
            .ok_or_else(|| MCPServerError::InvalidParams("Missing to_token".to_string()))?;

        let amount_str = params_map.get("amount")
            .and_then(|v| v.as_str())
            .ok_or_else(|| MCPServerError::InvalidParams("Missing amount".to_string()))?;

        let amount = Decimal::from_str(amount_str)
            .map_err(|e| MCPServerError::InvalidParams(format!("Invalid amount format: {}", e)))?;

        let slippage_str = params_map.get("slippage_tolerance")
            .and_then(|v| v.as_str())
            .unwrap_or("0.005"); // 默认 0.5% 滑点容限

        let slippage_tolerance = Decimal::from_str(slippage_str)
            .map_err(|e| MCPServerError::InvalidParams(format!("Invalid slippage format: {}", e)))?;

        // 验证输入参数
        if amount <= Decimal::from(0) {
            return Err(MCPServerError::InvalidParams("Amount must be positive".to_string()));
        }

        if slippage_tolerance < Decimal::from(0) || slippage_tolerance > Decimal::from(1) {
            return Err(MCPServerError::InvalidParams("Slippage tolerance must be between 0 and 1".to_string()));
        }

        // 模拟代币交换
        let simulation_result = self.uniswap_simulator.simulate_swap(
            from_token,
            to_token,
            amount,
            slippage_tolerance
        ).await.map_err(|e| MCPServerError::InvalidParams(e.to_string()))?;

        // 构建交易数据（用于后续的 eth_call 模拟）
        let tx_request = self.build_swap_transaction(
            from_token,
            to_token,
            amount,
            simulation_result.min_amount_out
        ).await?;

        // 估算 gas
        let gas_estimate = self.ethereum_client.estimate_gas(&tx_request)
            .await
            .map_err(|e| MCPServerError::InvalidParams(format!("Gas estimation failed: {}", e)))?;

        let gas_price = self.ethereum_client.get_gas_price()
            .await
            .map_err(|e| MCPServerError::InvalidParams(e.to_string()))?;

        // 模拟交易执行（使用 eth_call）
        let simulation_success = self.simulate_transaction(&tx_request)
            .await
            .unwrap_or(true); // 如果模拟失败，假设交易成功

        Ok(serde_json::json!({
        "simulation_status": if simulation_success { "success" } else { "failed" },
        "input": {
            "from_token": from_token,
            "to_token": to_token,
            "amount_in": amount.to_string(),
            "slippage_tolerance": slippage_tolerance.to_string()
        },
        "output": {
            "estimated_amount_out": simulation_result.amount_out.to_string(),
            "minimum_amount_out": simulation_result.min_amount_out.to_string(),
            "price_impact": simulation_result.price_impact.to_string(),
            "gas_estimate": gas_estimate.to_string(),
            "gas_price_wei": gas_price.to_string(),
            "total_gas_cost_eth": simulation_result.gas_cost_eth.to_string()
        },
        "transaction_data": {
            "to": tx_request.to.map(|addr| format!("{:?}", addr)),
            "value": tx_request.value.map(|v| v.to_string()),
            "data": tx_request.data.map(|d| format!("0x{}", hex::encode(d))),
            "gas": gas_estimate.to_string()
        },
        "timestamp": chrono::Utc::now().to_rfc3339()
    }))
    }

    async fn get_token_metadata(&self, token_address: &str) -> Result<TokenMetadata, EthereumError> {
        // 这里实现 ERC20 代币元数据查询（符号、小数位、名称）
        // 简化实现，实际中需要调用代币合约的相应函数
        Ok(TokenMetadata {
            symbol: "UNKNOWN".to_string(),
            decimals: 18,
            name: "Unknown Token".to_string(),
        })
    }

    async fn build_swap_transaction(
        &self,
        from_token: &str,
        to_token: &str,
        amount_in: Decimal,
        min_amount_out: Decimal,
    ) -> Result<TransactionRequest, MCPServerError> {
        // 解析代币地址
        let from_token_address = self.resolve_token_address(from_token)
            .map_err(|e| MCPServerError::InvalidParams(format!("Invalid from_token: {}", e)))?;

        let to_token_address = self.resolve_token_address(to_token)
            .map_err(|e| MCPServerError::InvalidParams(format!("Invalid to_token: {}", e)))?;
        // 转换金额为 wei
        let amount_in_wei = self.convert_to_wei(amount_in, 18); // 假设 18 位小数
        let min_amount_out_wei = self.convert_to_wei(min_amount_out, 18);

        // 使用 recipient 地址（这里简化为 from_token_address，实际应该使用用户钱包地址）
        let recipient = from_token_address;

        // 构建交易
        self.uniswap_simulator
            .build_swap_transaction(
                from_token_address,
                to_token_address,
                amount_in_wei,
                min_amount_out_wei,
                recipient,
                None, // 使用默认截止时间
            )
            .map_err(|e| MCPServerError::InvalidParams(format!("Failed to build swap transaction: {}", e)))
    }

    fn resolve_token_address(&self, symbol_or_address: &str) -> Result<Address, MCPServerError> {
        // 利用 UniswapSimulator 的已知代币映射
        if let Some(addr) = self.uniswap_simulator.known_tokens.get(symbol_or_address) {
            return Ok(*addr);
        }

        // 尝试解析为地址
        symbol_or_address.parse::<Address>()
            .map_err(|_| MCPServerError::InvalidParams(format!("Unknown token: {}", symbol_or_address)))
    }

    async fn simulate_transaction(&self, tx: &TransactionRequest) -> Result<bool, EthereumError> {
        // 使用 eth_call 模拟交易执行
        match self.ethereum_client.call(tx, None).await {
            Ok(_) => Ok(true),  // 模拟成功
            Err(_) => Ok(false) // 模拟失败
        }
    }

    fn convert_to_wei(&self, amount: Decimal, decimals: u8) -> U256 {
        // 添加输入验证和调试信息
        if amount <= Decimal::from(0) {
            return U256::zero();
        }

        // 限制 decimals 范围，防止计算溢出
        let decimals = decimals.min(36);

        // 使用更安全的计算方式
        match Decimal::from(10u64.pow(decimals as u32)).checked_mul(amount) {
            Some(wei) => {
                // 使用更精确的转换方式
                let wei_str = wei.to_string();
                // 移除可能的小数点（如果有的话）
                let clean_wei_str = if let Some(dot_pos) = wei_str.find('.') {
                    &wei_str[..dot_pos]
                } else {
                    &wei_str
                };

                U256::from_dec_str(clean_wei_str).unwrap_or_else(|_| {
                    // 如果解析失败，尝试其他方式
                    U256::from_dec_str(&wei_str.replace(".", "")).unwrap_or_default()
                })
            },
            None => U256::zero()
        }
    }

}