# rust-vantage-connector

Rust-клиент **Vantage Web Trading** (Hytech / product `VAU`): signed REST + public WebSocket.

Протокол портирован из Go (`internal/vantage` в [crypto-signals-bot](https://github.com/maksim-zakharov/crypto-signals-bot))
и дополнен auth/account/trade эндпоинтами из бандла web-trade.

Хост и credentials передаёт вызывающий код (пресеты — на фронте).

Внутренний крейт: на crates.io не публикуется. Подключение — локальный `path` к соседнему репозиторию.

## Авторизация

Основной путь — **email/password** Client Portal:

1. `POST …/hgw/auth-api/login/customer/pc/to_login`  
   email = `rsa2.<PKCS1v15 hex>`, password = MD5 hex, `loginMode: EMAILPASSWORD`
2. при необходимости `issueToken` → `xtoken`
3. trade host: `POST /api/trade/account/login` с `userToken` → trade-token

Non-browser HTTP часто режется **FEC/WAF + NECaptcha**. В **li-screener** логин по паролю идёт через WebView2 (`vantage_portal_browser_login`), xtoken передаётся в hub. Для CLI e2e — fallback `VANTAGE_USER_TOKEN` (cookie `xtoken`).

```rust
use rust_vantage_connector::{VantageClient, VantageConfig, VantageEndpoint};

#[tokio::main]
async fn main() -> rust_vantage_connector::Result<()> {
    let endpoint = VantageEndpoint::maikaihonua();
    let cfg = VantageConfig::new(endpoint)
        .with_portal_credentials("user@example.com", "password");
    // или после браузера: .with_user_token(xtoken).with_crm_user_id("10118298")
    let client = VantageClient::new(cfg)?;
    let session = client.login().await?;
    println!("account={}", session.account_id);
    Ok(())
}
```

## Тесты

```bash
cargo test
# live (нужен .env с EMAIL/PASSWORD и/или USER_TOKEN):
cargo test --features live --test live_e2e -- --ignored --nocapture
```

## License

MIT
