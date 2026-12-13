//! Rust-клиент **Vantage Web Trading** (Hytech / product `VAU`).
//!
//! Signed REST + public WSS. Хост и credentials передаёт вызывающий код —
//! библиотека не читает `.env` (кроме live-тестов с feature `live`).

#![deny(missing_docs)]

pub mod client;
pub mod config;
pub mod constants;
pub mod error;
pub mod models;
pub mod portal;
pub mod sign;
pub mod ws;

mod rest;

pub use client::VantageClient;
pub use config::{VantageConfig, VantageEndpoint};
pub use constants::{
    kline_channel_from_tf, period_minutes_from_tf, resolve_api_symbol, rest_base_from_ws_url,
    tf_from_kline_channel, DEFAULT_API_BASE_APAC, DEFAULT_PORTAL_BASE_APAC, DEFAULT_SERVER_ID,
    DEFAULT_WS_PUBLIC_APAC, QUOTE_SYMBOLS,
};
pub use error::{Error, Result};
pub use models::{
    AccountDetail, Candle, Order, Position, Session, SymbolDetail, SymbolListItem, TickerInfo,
    TradeAccount, WsCandle, WsQuote,
};
pub use portal::{jwt_sub, md5_hex, portal_login, rsa2_encrypt_email, PortalLoginResult};
pub use sign::{build_request_id, build_request_sign, build_x_user_id};
pub use ws::{build_subscribe_op, parse_upstream_message, ParsedUpstream};
