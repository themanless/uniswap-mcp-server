mod config;
mod ethereum;
mod mcp_server;
mod uniswap;

use crate::config::Config;
use crate::ethereum::EthereumClient;
use crate::mcp_server::{MCPServer, JSONRPCRequest};
use tokio::io::{self, AsyncBufReadExt, BufReader};
use tracing::{info, error};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 设置日志
    tracing_subscriber::fmt::init();

    info!("Starting Ethereum MCP Server...");

    // 加载配置
    let config = Config::from_env()?;
    info!("Configuration loaded: RPC_URL={}, CHAIN_ID={}", config.rpc_url, config.chain_id);

    // 初始化以太坊客户端
    let ethereum_client = EthereumClient::new(&config.rpc_url)
        .map_err(|e| anyhow::anyhow!("Failed to create Ethereum client: {}", e))?;

    // 创建 MCP 服务器
    let mcp_server = MCPServer::new(ethereum_client);

    info!("MCP Server started successfully");

    // 从标准输入读取 JSON-RPC 请求
    let stdin = io::stdin();
    let reader = BufReader::new(stdin);
    let mut lines = reader.lines();

    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }

        match serde_json::from_str::<JSONRPCRequest>(&line) {
            Ok(request) => {
                let response = mcp_server.handle_request(request).await;
                if let Ok(response_json) = serde_json::to_string(&response) {
                    println!("{}", response_json);
                }
            }
            Err(e) => {
                error!("Failed to parse request: {}", e);
            }
        }
    }

    Ok(())
}