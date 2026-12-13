//! Парсинг публичного WSS Vantage (`/ws/v2/public`).

use serde::Deserialize;
use serde_json::Value;

use crate::constants::tf_from_kline_channel;
use crate::models::{WsCandle, WsQuote};

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct UpstreamEnvelope {
    #[serde(default)]
    arg: UpstreamArg,
    #[serde(default)]
    bar_time: Option<String>,
    #[serde(default)]
    data: Value,
    #[serde(default)]
    event: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct UpstreamArg {
    #[serde(default)]
    channel: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct MarketRow {
    #[serde(default)]
    ask: String,
    #[serde(default)]
    bid: String,
    #[serde(default)]
    last_price: String,
    #[serde(default)]
    symbol: String,
    #[serde(default)]
    time: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct KlineRow {
    #[serde(default)]
    close_price: String,
    #[serde(default)]
    high_price: String,
    #[serde(default)]
    low_price: String,
    #[serde(default)]
    open_price: String,
    #[serde(default)]
    symbol: String,
    #[serde(default)]
    time: String,
    #[serde(default)]
    volume: String,
}

/// Результат разбора upstream WS-сообщения.
#[derive(Debug, Clone, Default)]
pub struct ParsedUpstream {
    /// Котировки.
    pub quotes: Vec<WsQuote>,
    /// Свечи.
    pub candles: Vec<WsCandle>,
    /// Ack subscribe/unsubscribe.
    pub is_subscribe_ack: bool,
}

/// Разбирает JSON Vantage WS.
pub fn parse_upstream_message(raw: &[u8]) -> ParsedUpstream {
    let Ok(env) = serde_json::from_slice::<UpstreamEnvelope>(raw) else {
        return ParsedUpstream::default();
    };
    if matches!(env.event.as_deref(), Some("subscribe" | "unsubscribe")) {
        return ParsedUpstream {
            is_subscribe_ack: true,
            ..Default::default()
        };
    }
    let channel = env.arg.channel.trim();
    if channel.is_empty() {
        return ParsedUpstream::default();
    }
    if channel.eq_ignore_ascii_case("market") {
        let rows: Vec<MarketRow> = serde_json::from_value(env.data).unwrap_or_default();
        let quotes = rows
            .into_iter()
            .filter_map(|row| {
                let q = market_row_to_quote(row);
                if q.symbol.is_empty() || q.price <= 0.0 {
                    None
                } else {
                    Some(q)
                }
            })
            .collect();
        return ParsedUpstream {
            quotes,
            ..Default::default()
        };
    }
    if channel.to_lowercase().starts_with("kline-") {
        let rows: Vec<KlineRow> = serde_json::from_value(env.data).unwrap_or_default();
        let tf = tf_from_kline_channel(channel);
        let bar_time = parse_i64_string(env.bar_time.as_deref().unwrap_or(""));
        let candles = rows
            .into_iter()
            .filter_map(|row| {
                let c = kline_row_to_candle(row, &tf, bar_time);
                if c.symbol.is_empty() || c.close <= 0.0 {
                    None
                } else {
                    Some(c)
                }
            })
            .collect();
        return ParsedUpstream {
            candles,
            ..Default::default()
        };
    }
    ParsedUpstream::default()
}

/// Исходящая команда subscribe/unsubscribe.
pub fn build_subscribe_op(op: &str, channel: &str, symbols: &[&str], server_id: i32) -> String {
    let time_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().to_string())
        .unwrap_or_default();
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos().to_string())
        .unwrap_or_default();
    serde_json::json!({
        "mobileType": "Win32",
        "compreType": "0",
        "time": time_ms,
        "op": op,
        "args": [{
            "channel": channel,
            "symbols": symbols,
            "serverId": server_id,
            "type": "ALL",
        }],
        "id": id,
    })
    .to_string()
}

fn market_row_to_quote(row: MarketRow) -> WsQuote {
    let bid = parse_f64(&row.bid);
    let ask = parse_f64(&row.ask);
    let last = parse_f64(&row.last_price);
    let mut price = last;
    if price <= 0.0 && bid > 0.0 && ask > 0.0 {
        price = (bid + ask) / 2.0;
    }
    if price <= 0.0 {
        price = bid;
    }
    if price <= 0.0 {
        price = ask;
    }
    WsQuote {
        symbol: row.symbol.trim().to_string(),
        bid,
        ask,
        last_price: last,
        price,
        timestamp: normalize_timestamp_ms(parse_i64_string(&row.time)),
    }
}

fn kline_row_to_candle(row: KlineRow, tf: &str, bar_time_ms: i64) -> WsCandle {
    let mut time_sec = normalize_timestamp_sec(bar_time_ms);
    if time_sec <= 0 {
        time_sec = normalize_timestamp_sec(parse_i64_string(&row.time));
    }
    WsCandle {
        symbol: row.symbol.trim().to_string(),
        tf: tf.to_string(),
        time: time_sec,
        open: parse_f64(&row.open_price),
        high: parse_f64(&row.high_price),
        low: parse_f64(&row.low_price),
        close: parse_f64(&row.close_price),
        volume: parse_f64(&row.volume),
    }
}

fn parse_f64(s: &str) -> f64 {
    s.trim().parse().unwrap_or(0.0)
}

fn parse_i64_string(s: &str) -> i64 {
    s.trim().parse().unwrap_or(0)
}

fn normalize_timestamp_ms(raw: i64) -> i64 {
    if raw <= 0 {
        return 0;
    }
    if raw > 1_000_000_000_000 {
        raw
    } else if raw > 1_000_000_000 {
        raw * 1000
    } else {
        raw
    }
}

fn normalize_timestamp_sec(raw: i64) -> i64 {
    let ms = normalize_timestamp_ms(raw);
    if ms <= 0 {
        0
    } else if ms > 1_000_000_000_000 {
        ms / 1000
    } else {
        ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{kline_channel_from_tf, resolve_api_symbol};

    #[test]
    fn resolve_and_channel() {
        assert_eq!(resolve_api_symbol("GOLD"), "XAUUSD");
        assert_eq!(kline_channel_from_tf("15m").as_deref(), Some("kline-15m"));
    }

    #[test]
    fn parse_market_quote() {
        let raw = br#"{"arg":{"channel":"market","serverId":401,"symbols":["XAUUSD"],"type":"ALL"},"data":[{"ask":"2650.1","bid":"2650.0","lastPrice":"2650.05","symbol":"XAUUSD","time":"1700000000000"}],"dt":1}"#;
        let parsed = parse_upstream_message(raw);
        assert_eq!(parsed.quotes.len(), 1);
        assert_eq!(parsed.quotes[0].symbol, "XAUUSD");
        assert!(parsed.quotes[0].price > 0.0);
    }

    #[test]
    fn parse_subscribe_ack() {
        let raw = br#"{"event":"subscribe","code":"0","msg":"ok"}"#;
        let parsed = parse_upstream_message(raw);
        assert!(parsed.is_subscribe_ack);
        assert!(parsed.quotes.is_empty());
    }

    #[test]
    fn parse_kline() {
        let raw = br#"{"arg":{"channel":"kline-15m","serverId":401,"symbols":["XAUUSD"],"type":"ALL"},"barTime":"1700000000000","data":[{"openPrice":"1","highPrice":"2","lowPrice":"0.5","closePrice":"1.5","symbol":"XAUUSD","time":"1700000000000","volume":"10"}]}"#;
        let parsed = parse_upstream_message(raw);
        assert_eq!(parsed.candles.len(), 1);
        assert_eq!(parsed.candles[0].tf, "15m");
        assert_eq!(parsed.candles[0].close, 1.5);
    }
}
