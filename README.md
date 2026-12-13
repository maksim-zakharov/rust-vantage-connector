# rust-vantage-connector

Rust-клиент **Vantage Web Trading** (Hytech / product `VAU`): signed REST + public WebSocket.

Протокол портирован из Go (`internal/vantage` в [crypto-signals-bot](https://github.com/maksim-zakharov/crypto-signals-bot))
и дополнен auth/account/trade эндпоинтами из бандла web-trade.

Хост и credentials передаёт вызывающий код (пресеты — на фронте).

## Пример

```rust
use rust_vantage_connector::{VantageClient, VantageConfig, VantageEndpoint};

#[tokio::main]
async fn main() -> rust_vantage_connector::Result<()> {
    let endpoint = VantageEndpoint::apac();
    let cfg = VantageConfig::new(endpoint)
        .with_session("account_id", "crm_user_id", "trade_token");
    let client = VantageClient::new(cfg);
    let symbols = client.symbol_list().await?;
    println!("symbols: {}", symbols.len());
    Ok(())
}
```

## Тесты

```bash
cargo test
# live (нужен .env):
cargo test --features live --test live_e2e -- --ignored --nocapture
```

## License

MIT
