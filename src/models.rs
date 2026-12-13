//! DTO ответов Vantage REST / WS.

use serde::{Deserialize, Serialize};

/// Свеча (unix seconds).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candle {
    /// Unix sec.
    pub time: i64,
    /// Open.
    pub open: f64,
    /// High.
    pub high: f64,
    /// Low.
    pub low: f64,
    /// Close.
    pub close: f64,
    /// Volume.
    pub volume: f64,
}

/// Ответ `/api/trade/symbol/getDetail`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SymbolDetail {
    /// API-символ (добавляем мы).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    /// GTC.
    #[serde(default)]
    pub gtc: Option<String>,
    /// Long swap rate.
    #[serde(default)]
    pub long_rate: Option<String>,
    /// Short swap rate.
    #[serde(default)]
    pub short_rate: Option<String>,
    /// Margin lock.
    #[serde(default)]
    pub margin_lock: Option<String>,
    /// Settlement interval hours.
    #[serde(default)]
    pub settlement_interval_hours: Option<i32>,
    /// Settlement times.
    #[serde(default)]
    pub settlement_times: Vec<String>,
    /// День тройного свопа.
    #[serde(default)]
    pub swap: Option<String>,
    /// Swap buy (points).
    #[serde(default)]
    pub swap_buy: Option<String>,
    /// Swap sell (points).
    #[serde(default)]
    pub swap_sell: Option<String>,
    /// Swap mode.
    #[serde(default)]
    pub swap_mode: Option<String>,
}

/// Элемент `/api/trade/symbol/getList`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SymbolListItem {
    /// Торговый символ.
    pub symbol: String,
    /// Базовый символ.
    #[serde(default)]
    pub base_symbol: Option<String>,
    /// Группа.
    #[serde(default)]
    pub group_name: Option<String>,
    /// Описание.
    #[serde(default)]
    pub comment: Option<String>,
    /// Digits.
    #[serde(default)]
    pub digits: i32,
    /// Contract size.
    #[serde(default)]
    pub contract_size: f64,
    /// Currency.
    #[serde(default)]
    pub currency: Option<String>,
    /// Tick size.
    #[serde(default)]
    pub tick_size: f64,
    /// Min volume.
    #[serde(default)]
    pub min_volume: f64,
    /// Max volume.
    #[serde(default)]
    pub max_volume: f64,
    /// Step volume.
    #[serde(default)]
    pub step_volume: f64,
    /// Leverage.
    #[serde(default)]
    pub leverage: i32,
    /// Bid.
    #[serde(default)]
    pub bid: f64,
    /// Ask.
    #[serde(default)]
    pub ask: f64,
    /// Last / closePrice.
    #[serde(default)]
    pub last: f64,
    /// Enable.
    #[serde(default)]
    pub enable: i32,
    /// Trade.
    #[serde(default)]
    pub trade: i32,
}

/// Тикер TradeFi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickerInfo {
    /// Symbol.
    pub symbol: String,
    /// Contract (обычно = symbol).
    pub contract: String,
    /// Last.
    #[serde(default)]
    pub last: f64,
    /// Bid.
    #[serde(default)]
    pub bid: f64,
    /// Ask.
    #[serde(default)]
    pub ask: f64,
}

/// Live-котировка market-канала.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WsQuote {
    /// Symbol.
    pub symbol: String,
    /// Bid.
    pub bid: f64,
    /// Ask.
    pub ask: f64,
    /// Last price.
    pub last_price: f64,
    /// Mid / last.
    pub price: f64,
    /// Timestamp ms.
    #[serde(default)]
    pub timestamp: i64,
}

/// Live-свеча kline-канала.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WsCandle {
    /// Symbol.
    pub symbol: String,
    /// TF (`15m`).
    pub tf: String,
    /// Unix sec.
    pub time: i64,
    /// OHLC + volume.
    pub open: f64,
    /// High.
    pub high: f64,
    /// Low.
    pub low: f64,
    /// Close.
    pub close: f64,
    /// Volume.
    pub volume: f64,
}

/// Счёт из `listAccount` (`listTradingAccount[]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TradeAccount {
    /// Account code / id (`accountCd`).
    #[serde(default, rename = "accountCd", alias = "account")]
    pub account: String,
    /// Currency.
    #[serde(default)]
    pub currency: Option<String>,
    /// Server id (`accountServer`).
    #[serde(default, rename = "accountServer", alias = "serverId")]
    pub server_id: Option<i32>,
    /// Прочие поля upstream (type/platform/…).
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Детали счёта / equity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AccountDetail {
    /// Balance.
    #[serde(default)]
    pub balance: Option<String>,
    /// Equity.
    #[serde(default)]
    pub equity: Option<String>,
    /// Margin used.
    #[serde(default)]
    pub margin_used: Option<String>,
    /// Free margin.
    #[serde(default)]
    pub margin_free: Option<String>,
    /// PnL.
    #[serde(default)]
    pub pnl: Option<String>,
    /// Leverage.
    #[serde(default)]
    pub leverage: Option<serde_json::Value>,
    /// Raw extras.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Открытая позиция.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    /// Position id.
    #[serde(default, alias = "positionId", alias = "id")]
    pub id: Option<String>,
    /// Symbol.
    #[serde(default)]
    pub symbol: Option<String>,
    /// Side / orderType.
    #[serde(default, alias = "orderType")]
    pub side: Option<serde_json::Value>,
    /// Volume.
    #[serde(default)]
    pub volume: Option<String>,
    /// Open price.
    #[serde(default, alias = "openPrice")]
    pub open_price: Option<String>,
    /// Current price.
    #[serde(default)]
    pub price: Option<String>,
    /// PnL.
    #[serde(default)]
    pub pnl: Option<String>,
    /// Raw.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Отложенный / рабочий ордер.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    /// Order id.
    #[serde(default, alias = "orderId", alias = "id")]
    pub id: Option<String>,
    /// Symbol.
    #[serde(default)]
    pub symbol: Option<String>,
    /// Volume.
    #[serde(default)]
    pub volume: Option<String>,
    /// Order price.
    #[serde(default, alias = "orderPrice")]
    pub order_price: Option<String>,
    /// Status.
    #[serde(default)]
    pub status: Option<serde_json::Value>,
    /// Raw.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Сессия после portal / account login.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Session {
    /// CRM user id.
    pub crm_user_id: String,
    /// Portal userToken (xtoken).
    pub user_token: String,
    /// Trading account id.
    pub account_id: String,
    /// Header trade-token.
    pub trade_token: String,
    /// serverId (может отличаться от endpoint).
    pub server_id: Option<i32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_symbol_detail() {
        let raw = r#"{"gtc":"Good till canceled","longRate":null,"marginLock":"0.0","settlementIntervalHours":null,"settlementTimes":[],"shortRate":null,"swap":"Wednesday","swapBuy":"12.96","swapMode":"In points","swapSell":"-62.89"}"#;
        let detail: SymbolDetail = serde_json::from_str(raw).unwrap();
        assert_eq!(detail.swap.as_deref(), Some("Wednesday"));
        assert_eq!(detail.swap_buy.as_deref(), Some("12.96"));
        assert_eq!(detail.margin_lock.as_deref(), Some("0.0"));
        assert!(detail.long_rate.is_none());
    }

    #[test]
    fn parse_list_trading_account() {
        let raw = serde_json::json!({
            "accountCd": "34456115",
            "accountServer": 401,
            "accountType": 15,
            "currency": "USD",
            "platform": 5,
            "type": 1
        });
        let a: TradeAccount = serde_json::from_value(raw).unwrap();
        assert_eq!(a.account, "34456115");
        assert_eq!(a.server_id, Some(401));
        assert_eq!(a.currency.as_deref(), Some("USD"));
    }
}
