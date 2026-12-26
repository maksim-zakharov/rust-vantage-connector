# rust-vantage-connector — контекст для LLM

Rust-клиент **Vantage Web Trading** (Hytech/VAU): signed REST + public WSS.
Источник: `crypto-signals-bot/golang/internal/vantage` + бандл `secure.vantagemarketapac.com/web-trade`.

Хост (`api_base` / WS) и credentials передаёт вызывающий код — библиотека не читает `.env`
(кроме live-тестов с feature `live`).

## Auth (email/password)

1. Portal: `to_login` (RSA2 email + MD5 password) → `xtoken` / JWT `sub` = crmUserId.  
   Non-browser → FEC/WAF 403; в **li-screener** — `vantage_portal_browser_login` (WebView2).
2. Trade: `listAccount` (`crmUserId` + `userToken`) → `accountCd`;  
   `account/login` (`account` + `userToken`) → trade-token.
3. CLI fallback: `VANTAGE_USER_TOKEN` (+ опционально `VANTAGE_CRM_USER_ID`).

## Preflight

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

Live e2e:

```bash
cargo test --features live --test live_e2e -- --ignored --nocapture
```

## Публикация

Крейт внутренний: `publish = false`. На crates.io не публиковать.
Потребители подключают его локальным `path` к соседнему репозиторию.
