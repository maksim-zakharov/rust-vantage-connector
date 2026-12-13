//! Live e2e: login → symbol_list / symbol_detail / candles / account / positions / orders.
//!
//! ```bash
//! cargo test --features live --test live_e2e -- --ignored --nocapture
//! ```

#![cfg(feature = "live")]

use std::env;
use std::time::{SystemTime, UNIX_EPOCH};

use rust_vantage_connector::{VantageClient, VantageConfig, VantageEndpoint};

fn load_config() -> Option<VantageConfig> {
    let _ = dotenvy::dotenv();
    let api_base = env::var("VANTAGE_API_BASE").ok()?;
    let ws_public = env::var("VANTAGE_WS_PUBLIC")
        .unwrap_or_else(|_| format!("{}/ws/v2/public", api_base.replace("https://", "wss://")));
    let server_id: i32 = env::var("VANTAGE_SERVER_ID")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(401);

    let mut endpoint = VantageEndpoint::new(api_base, ws_public, server_id);
    if let Ok(portal) = env::var("VANTAGE_PORTAL_BASE") {
        endpoint = endpoint.with_portal_base(portal);
    }
    if let Ok(priv_ws) = env::var("VANTAGE_WS_PRIVATE") {
        endpoint = endpoint.with_ws_private(priv_ws);
    }

    let mut cfg = VantageConfig::new(endpoint);

    let email = env::var("VANTAGE_EMAIL").unwrap_or_default();
    let password = env::var("VANTAGE_PASSWORD").unwrap_or_default();
    let has_portal = !email.trim().is_empty() && !password.trim().is_empty();
    if has_portal {
        cfg = cfg.with_portal_credentials(email, password);
    }

    // Fallback-токены — только если нет email/password, либо как запас после WAF.
    if let Ok(token) = env::var("VANTAGE_USER_TOKEN") {
        if !token.trim().is_empty() {
            cfg = cfg.with_user_token(token);
        }
    }
    if let Ok(crm) = env::var("VANTAGE_CRM_USER_ID") {
        if !crm.trim().is_empty() {
            cfg = cfg.with_crm_user_id(crm);
        }
    }

    // Готовую trade-сессию не подставляем, если логинимся по паролю.
    if !has_portal {
        let account = env::var("VANTAGE_ACCOUNT_ID").unwrap_or_default();
        let trade = env::var("VANTAGE_TRADE_TOKEN").unwrap_or_default();
        let crm = cfg.crm_user_id.clone();
        if !account.trim().is_empty() && !crm.trim().is_empty() && !trade.trim().is_empty() {
            cfg = cfg.with_session(account, crm, trade);
        }
    }

    if cfg.has_session() || cfg.has_portal_credentials() || !cfg.user_token.trim().is_empty() {
        Some(cfg)
    } else {
        None
    }
}

fn now_sec() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[tokio::test]
#[ignore = "нужен .env с VANTAGE_* credentials"]
async fn live_login_and_market_reads() {
    let Some(cfg) = load_config() else {
        panic!(
            "задайте VANTAGE_API_BASE и (EMAIL/PASSWORD или USER_TOKEN+CRM+ACCOUNT или полную SESSION) в .env"
        );
    };
    let _ = tracing_subscriber::fmt()
        .with_env_filter("rust_vantage_connector=info")
        .try_init();

    let client = VantageClient::new(cfg).expect("client");

    let session = client.login().await.expect("login");
    println!(
        "login ok account={} crm={} user_token_len={}",
        session.account_id,
        session.crm_user_id,
        session.user_token.len()
    );

    let symbols = client.symbol_list().await.expect("symbol_list");
    assert!(
        !symbols.is_empty(),
        "каталог символов пуст — проверьте host/сессию"
    );
    println!("symbols: {}", symbols.len());

    let sample = symbols
        .iter()
        .find(|s| s.symbol == "XAUUSD" || s.symbol == "EURUSD")
        .or_else(|| symbols.first())
        .expect("хотя бы один символ");
    println!(
        "sample {} digits={} bid={} ask={}",
        sample.symbol, sample.digits, sample.bid, sample.ask
    );

    let detail = client
        .symbol_detail(&sample.symbol)
        .await
        .expect("symbol_detail");
    println!("detail: {:?}", detail.as_ref().map(|d| &d.swap));

    let to = now_sec();
    let from = to - 3 * 24 * 3600;
    let candles = client
        .candles(&sample.symbol, from, to, "15m")
        .await
        .expect("candles");
    println!("candles {}: {}", sample.symbol, candles.len());
    assert!(
        !candles.is_empty(),
        "ожидали историю свечей по {}",
        sample.symbol
    );

    let tickers = client.tickers().await.expect("tickers");
    println!("tickers TradeFi: {}", tickers.len());

    match client.account_detail().await {
        Ok(a) => println!("account equity={:?} balance={:?}", a.equity, a.balance),
        Err(e) => println!("account_detail skip: {e}"),
    }

    match client.positions().await {
        Ok(p) => println!("positions: {}", p.len()),
        Err(e) => println!("positions skip: {e}"),
    }

    match client.orders().await {
        Ok(o) => println!("orders: {}", o.len()),
        Err(e) => println!("orders skip: {e}"),
    }

    let quotes = client
        .fetch_quotes_once(&[sample.symbol.clone()], std::time::Duration::from_secs(3))
        .await
        .unwrap_or_default();
    println!("ws quotes once: {}", quotes.len());
}
