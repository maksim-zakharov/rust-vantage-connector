//! Signed REST клиент Vantage Web Trading.

use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use flate2::read::GzDecoder;
use parking_lot::RwLock;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::constants::{
    period_minutes_from_tf, resolve_api_symbol, API_IP, API_MODEL, API_PRODUCT, API_SIGN_KEY,
    API_SOURCE_PC, API_SYSTEM_TYPE, API_X_USER_HMAC_KEY, KLINE_MAX_PAGES, KLINE_PAGE_SIZE,
};
use crate::error::{Error, Result};
use crate::models::{
    AccountDetail, Candle, Order, Position, Session, SymbolDetail, SymbolListItem, TradeAccount,
};
use crate::sign::{build_request_id, build_request_sign, build_x_user_id};
use crate::VantageConfig;

#[derive(Debug, Deserialize)]
struct ApiEnvelope {
    code: i64,
    #[serde(default)]
    msg: Value,
    #[serde(default)]
    data: Value,
}

#[derive(Debug, Deserialize)]
struct KlineDataPayload {
    #[serde(default)]
    klines: Vec<KlineApiRow>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct KlineApiRow {
    #[serde(default)]
    timestamp: FlexibleNumber,
    #[serde(default)]
    open_price: FlexibleNumber,
    #[serde(default)]
    high_price: FlexibleNumber,
    #[serde(default)]
    low_price: FlexibleNumber,
    #[serde(default)]
    close_price: FlexibleNumber,
    #[serde(default)]
    open: FlexibleNumber,
    #[serde(default)]
    high: FlexibleNumber,
    #[serde(default)]
    low: FlexibleNumber,
    #[serde(default)]
    close: FlexibleNumber,
    #[serde(default)]
    volume: FlexibleNumber,
}

#[derive(Debug, Default, Clone)]
struct FlexibleNumber(Option<f64>, Option<String>);

impl<'de> Deserialize<'de> for FlexibleNumber {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let v = Value::deserialize(deserializer)?;
        Ok(match v {
            Value::Null => Self(None, None),
            Value::Number(n) => Self(n.as_f64(), Some(n.to_string())),
            Value::String(s) => {
                let f = s.trim().parse::<f64>().ok();
                Self(f, Some(s))
            }
            _ => Self(None, None),
        })
    }
}

impl FlexibleNumber {
    fn as_f64(&self) -> f64 {
        self.0.unwrap_or(0.0)
    }

    fn as_i64(&self) -> Option<i64> {
        if let Some(s) = &self.1 {
            if let Ok(v) = s.trim().parse::<i64>() {
                return Some(v);
            }
        }
        self.0.map(|f| f as i64)
    }

    fn is_explicit_zero(&self) -> bool {
        matches!(self.1.as_deref(), Some("0" | "0.0" | "0.00")) || self.0 == Some(0.0)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SymbolListRoot {
    #[serde(default)]
    product_list: Vec<SymbolListGroup>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SymbolListGroup {
    #[serde(default)]
    group_name: String,
    #[serde(default)]
    symbol_list: Vec<SymbolListApiRow>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct SymbolListApiRow {
    #[serde(default)]
    symbol: String,
    #[serde(default)]
    base_symbol: String,
    #[serde(default)]
    comment: String,
    #[serde(default)]
    digits: i32,
    #[serde(default)]
    contract_size: FlexibleNumber,
    #[serde(default)]
    currency: String,
    #[serde(default)]
    tick_size: FlexibleNumber,
    #[serde(default)]
    min_volume: FlexibleNumber,
    #[serde(default)]
    max_volume: FlexibleNumber,
    #[serde(default)]
    step_volume: FlexibleNumber,
    #[serde(default)]
    leverage: i32,
    #[serde(default)]
    bid: FlexibleNumber,
    #[serde(default)]
    ask: FlexibleNumber,
    #[serde(default)]
    close_price: FlexibleNumber,
    #[serde(default)]
    enable: i32,
    #[serde(default)]
    trade: i32,
}

/// Внутренний REST-слой.
pub(crate) struct RestClient {
    http: reqwest::Client,
    api_base: String,
    server_id: i32,
    session: RwLock<Session>,
}

impl RestClient {
    pub(crate) fn new(cfg: &VantageConfig) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        let session = Session {
            crm_user_id: cfg.crm_user_id.clone(),
            user_token: cfg.user_token.clone(),
            account_id: cfg.account_id.clone(),
            trade_token: cfg.trade_token.clone(),
            server_id: Some(cfg.endpoint.server_id),
        };
        Ok(Self {
            http,
            api_base: cfg.endpoint.api_base.trim_end_matches('/').to_string(),
            server_id: cfg.endpoint.server_id,
            session: RwLock::new(session),
        })
    }

    pub(crate) fn session(&self) -> Session {
        self.session.read().clone()
    }

    pub(crate) fn set_session(&self, session: Session) {
        *self.session.write() = session;
    }

    pub(crate) fn update_trade_token(&self, token: impl Into<String>) {
        self.session.write().trade_token = token.into();
    }

    pub(crate) fn require_session(&self) -> Result<Session> {
        let s = self.session();
        if s.account_id.trim().is_empty()
            || s.crm_user_id.trim().is_empty()
            || s.trade_token.trim().is_empty()
        {
            return Err(Error::MissingSession);
        }
        Ok(s)
    }

    /// Одна страница kline.
    pub(crate) async fn query_klines(
        &self,
        symbol: &str,
        period_minutes: i32,
        to_cursor: &str,
    ) -> Result<Vec<Candle>> {
        let symbol = resolve_api_symbol(symbol);
        if symbol.is_empty() || period_minutes <= 0 {
            return Err(Error::InvalidParams);
        }
        let session = self.require_session()?;
        let body = json!({
            "period": period_minutes,
            "symbol": symbol,
            "size": KLINE_PAGE_SIZE,
            "to": to_cursor,
            "account": session.account_id,
            "source": API_SOURCE_PC,
        });
        let env = self.signed_post("/api/kline/query", body, false).await?;
        if env.data.is_null() {
            return Ok(Vec::new());
        }
        let payload: KlineDataPayload = serde_json::from_value(env.data)?;
        Ok(payload
            .klines
            .into_iter()
            .filter_map(map_kline_row)
            .collect())
    }

    /// History с пагинацией.
    pub(crate) async fn fetch_history(
        &self,
        symbol: &str,
        period_minutes: i32,
        from_sec: i64,
        to_sec: i64,
    ) -> Result<Vec<Candle>> {
        let mut all = Vec::with_capacity(KLINE_PAGE_SIZE as usize);
        let mut cursor = if to_sec > 0 {
            to_sec.to_string()
        } else {
            String::new()
        };
        let mut prev_oldest = 0_i64;
        for _ in 0..KLINE_MAX_PAGES {
            let rows = self.query_klines(symbol, period_minutes, &cursor).await?;
            if rows.is_empty() {
                break;
            }
            let oldest = rows.iter().map(|c| c.time).min().unwrap_or(0);
            all.extend(rows.iter().cloned());
            if from_sec > 0 && oldest <= from_sec {
                break;
            }
            if rows.len() < KLINE_PAGE_SIZE as usize {
                break;
            }
            if prev_oldest > 0 && oldest >= prev_oldest {
                break;
            }
            prev_oldest = oldest;
            cursor = oldest.to_string();
        }

        let mut seen = std::collections::HashSet::new();
        let mut filtered: Vec<Candle> = all
            .into_iter()
            .filter(|row| {
                if from_sec > 0 && row.time < from_sec {
                    return false;
                }
                if to_sec > 0 && row.time > to_sec {
                    return false;
                }
                seen.insert(row.time)
            })
            .collect();
        filtered.sort_by_key(|c| c.time);
        Ok(filtered)
    }

    /// Candles по tf-строке.
    pub(crate) async fn get_candles(
        &self,
        symbol: &str,
        from_sec: i64,
        to_sec: i64,
        tf: &str,
    ) -> Result<Vec<Candle>> {
        let period =
            period_minutes_from_tf(tf).ok_or_else(|| Error::UnsupportedTf(tf.to_string()))?;
        self.fetch_history(symbol, period, from_sec, to_sec).await
    }

    pub(crate) async fn get_symbol_detail(&self, symbol: &str) -> Result<Option<SymbolDetail>> {
        let symbol = resolve_api_symbol(symbol);
        if symbol.is_empty() {
            return Err(Error::InvalidParams);
        }
        let session = self.require_session()?;
        let body = json!({
            "account": session.account_id,
            "symbol": symbol,
            "source": API_SOURCE_PC,
        });
        let env = self
            .signed_post("/api/trade/symbol/getDetail", body, false)
            .await?;
        if env.data.is_null() {
            return Ok(None);
        }
        let mut detail: SymbolDetail = serde_json::from_value(env.data)?;
        detail.symbol = Some(symbol);
        Ok(Some(detail))
    }

    pub(crate) async fn get_symbol_list(&self) -> Result<Vec<SymbolListItem>> {
        let session = self.require_session()?;
        let body = json!({
            "account": session.account_id,
            "source": API_SOURCE_PC,
        });
        let env = self
            .signed_post("/api/trade/symbol/getList", body, false)
            .await?;
        let plain = decode_possibly_gzip_base64(&env.data)?;
        let root: SymbolListRoot = serde_json::from_slice(&plain)?;
        let mut out = Vec::with_capacity(256);
        for group in root.product_list {
            for row in group.symbol_list {
                let sym = row.symbol.trim();
                if sym.is_empty() {
                    continue;
                }
                out.push(SymbolListItem {
                    symbol: sym.to_string(),
                    base_symbol: non_empty(row.base_symbol),
                    group_name: non_empty(group.group_name.clone()),
                    comment: non_empty(row.comment),
                    digits: row.digits,
                    contract_size: row.contract_size.as_f64(),
                    currency: non_empty(row.currency),
                    tick_size: row.tick_size.as_f64(),
                    min_volume: row.min_volume.as_f64(),
                    max_volume: row.max_volume.as_f64(),
                    step_volume: row.step_volume.as_f64(),
                    leverage: row.leverage,
                    bid: row.bid.as_f64(),
                    ask: row.ask.as_f64(),
                    last: row.close_price.as_f64(),
                    enable: row.enable,
                    trade: row.trade,
                });
            }
        }
        Ok(out)
    }

    /// `POST /api/trade/account/login` с userToken + account → trade-token.
    pub(crate) async fn account_login(&self, user_token: &str) -> Result<String> {
        if user_token.trim().is_empty() {
            return Err(Error::MissingUserToken);
        }
        let session = self.session();
        if session.account_id.trim().is_empty() {
            return Err(Error::protocol(
                "account/login: пустой account — сначала listAccount или VANTAGE_ACCOUNT_ID",
            ));
        }
        let body = json!({
            "userToken": user_token,
            "account": session.account_id,
            "crmUserId": session.crm_user_id,
            "source": API_SOURCE_PC,
        });
        let env = self
            .signed_post("/api/trade/account/login", body, true)
            .await?;
        let token = env
            .data
            .get("token")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        if token.is_empty() {
            return Err(Error::protocol("account/login: пустой token"));
        }
        self.update_trade_token(&token);
        {
            let mut s = self.session.write();
            s.user_token = user_token.to_string();
        }
        Ok(token)
    }

    pub(crate) async fn list_accounts(&self) -> Result<Vec<TradeAccount>> {
        let session = self.session();
        if session.crm_user_id.trim().is_empty() {
            return Err(Error::protocol("listAccount: пустой crmUserId"));
        }
        if session.user_token.trim().is_empty() {
            return Err(Error::MissingUserToken);
        }
        let body = json!({
            "source": API_SOURCE_PC,
            "crmUserId": session.crm_user_id,
            "userToken": session.user_token,
        });
        let env = self
            .signed_post("/api/trade/listAccount", body, true)
            .await?;
        parse_list_or_wrap::<TradeAccount>(
            &env.data,
            &["listTradingAccount", "list", "accountList", "accounts"],
        )
    }

    pub(crate) async fn get_account_detail(&self) -> Result<AccountDetail> {
        let session = self.require_session()?;
        let body = json!({
            "account": session.account_id,
            "token": session.trade_token,
            "source": API_SOURCE_PC,
        });
        let env = self
            .signed_post("/api/trade/account/getDetail", body, false)
            .await?;
        Ok(serde_json::from_value(env.data)?)
    }

    pub(crate) async fn get_positions(&self) -> Result<Vec<Position>> {
        let body = json!({ "source": API_SOURCE_PC });
        let env = self
            .signed_post("/api/trade/position/getList", body, false)
            .await?;
        parse_list_or_wrap::<Position>(&env.data, &["list", "positionList", "positions"])
    }

    pub(crate) async fn get_orders(&self) -> Result<Vec<Order>> {
        let body = json!({ "source": API_SOURCE_PC });
        let env = self
            .signed_post("/api/trade/order/getList", body, false)
            .await?;
        parse_list_or_wrap::<Order>(&env.data, &["list", "orderList", "orders"])
    }

    pub(crate) async fn account_logout(&self) -> Result<()> {
        let session = self.session();
        let body = json!({
            "account": session.account_id,
            "source": API_SOURCE_PC,
        });
        let _ = self
            .signed_post("/api/trade/account/logout", body, true)
            .await;
        let mut s = self.session.write();
        s.trade_token.clear();
        Ok(())
    }

    /// Открыть market-позицию (`feature = "trade"`).
    pub(crate) async fn open_position(&self, data: Value) -> Result<Value> {
        let env = self
            .signed_post("/api/trade/position/open", data, false)
            .await?;
        Ok(env.data)
    }

    pub(crate) async fn create_pending_order(&self, data: Value) -> Result<Value> {
        let env = self
            .signed_post("/api/trade/order/pending", data, false)
            .await?;
        Ok(env.data)
    }

    pub(crate) async fn close_positions(&self, data: Value) -> Result<Value> {
        let env = self
            .signed_post("/api/trade/position/close", data, false)
            .await?;
        Ok(env.data)
    }

    pub(crate) async fn cancel_orders(&self, data: Value) -> Result<Value> {
        let env = self
            .signed_post("/api/trade/order/cancel", data, false)
            .await?;
        Ok(env.data)
    }

    async fn signed_post(
        &self,
        path: &str,
        mut body: Value,
        not_carry_account: bool,
    ) -> Result<ApiEnvelope> {
        let session = self.session();
        if !not_carry_account {
            if let Some(obj) = body.as_object_mut() {
                if !obj.contains_key("account") && !session.account_id.is_empty() {
                    obj.insert("account".into(), json!(session.account_id));
                }
                if !obj.contains_key("source") {
                    obj.insert("source".into(), json!(API_SOURCE_PC));
                }
            }
        } else if let Some(obj) = body.as_object_mut() {
            if !obj.contains_key("source") {
                obj.insert("source".into(), json!(API_SOURCE_PC));
            }
        }

        let ts = now_millis();
        let req_uuid = uuid::Uuid::new_v4().to_string();
        let sign = build_request_sign(ts, API_PRODUCT, API_MODEL, API_IP, &req_uuid, API_SIGN_KEY);
        let crm = if session.crm_user_id.is_empty() {
            "0"
        } else {
            session.crm_user_id.as_str()
        };
        let account = if session.account_id.is_empty() {
            "0"
        } else {
            session.account_id.as_str()
        };
        let x_user = build_x_user_id(crm, API_X_USER_HMAC_KEY);
        let request_id = build_request_id(account, crm);
        let server_id = session.server_id.unwrap_or(self.server_id);
        let tz = local_timezone_hours();

        let url = format!("{}{path}", self.api_base);
        let mut req = self
            .http
            .post(&url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/plain, */*")
            .header("Accept-Language", "en")
            .header("product", API_PRODUCT)
            .header("model", API_MODEL)
            .header("systemType", API_SYSTEM_TYPE)
            .header("ip", API_IP)
            .header("uuid", &req_uuid)
            .header("ts", ts.to_string())
            .header("sign", sign)
            .header("serverId", server_id.to_string())
            .header("timeZone", tz.to_string())
            .header("requestId", request_id)
            .header("X-User-Id", x_user)
            .json(&body);

        if !session.trade_token.is_empty() {
            req = req.header("trade-token", &session.trade_token);
        }

        let resp = req.send().await?;
        let status = resp.status().as_u16();
        let raw = resp.bytes().await?;
        if !(200..300).contains(&status) {
            let body = String::from_utf8_lossy(&raw);
            return Err(Error::Http {
                status,
                body: truncate(&body, 200),
            });
        }
        let env: ApiEnvelope = serde_json::from_slice(&raw)?;
        if env.code != 0 {
            return Err(Error::Api {
                code: env.code,
                msg: value_to_string(&env.msg),
            });
        }
        Ok(env)
    }
}

fn map_kline_row(row: KlineApiRow) -> Option<Candle> {
    let mut ts = row.timestamp.as_i64()?;
    if ts <= 0 {
        return None;
    }
    if ts > 1_000_000_000_000 {
        ts /= 1000;
    }
    let open = first_number(&row.open, &row.open_price);
    let high = first_number(&row.high, &row.high_price);
    let low = first_number(&row.low, &row.low_price);
    let close = first_number(&row.close, &row.close_price);
    let volume = row.volume.as_f64();
    if close <= 0.0 && open <= 0.0 {
        return None;
    }
    Some(Candle {
        time: ts,
        open,
        high,
        low,
        close,
        volume,
    })
}

fn first_number(a: &FlexibleNumber, b: &FlexibleNumber) -> f64 {
    if a.0.is_some() || a.is_explicit_zero() {
        return a.as_f64();
    }
    if b.0.is_some() || b.is_explicit_zero() {
        return b.as_f64();
    }
    0.0
}

/// data как base64(gzip(json)) или сырой JSON.
pub(crate) fn decode_possibly_gzip_base64(data: &Value) -> Result<Vec<u8>> {
    match data {
        Value::Null => Ok(b"{}".to_vec()),
        Value::Object(_) | Value::Array(_) => Ok(serde_json::to_vec(data)?),
        Value::String(s) => {
            let decoded = B64
                .decode(s.trim())
                .map_err(|e| Error::protocol(format!("base64: {e}")))?;
            if decoded.len() >= 2 && decoded[0] == 0x1f && decoded[1] == 0x8b {
                let mut gr = GzDecoder::new(&decoded[..]);
                let mut out = Vec::new();
                gr.read_to_end(&mut out)?;
                Ok(out)
            } else {
                Ok(decoded)
            }
        }
        _ => Err(Error::protocol("unexpected symbol list data type")),
    }
}

fn parse_list_or_wrap<T: DeserializeOwned>(data: &Value, keys: &[&str]) -> Result<Vec<T>> {
    if data.is_null() {
        return Ok(Vec::new());
    }
    if let Ok(list) = serde_json::from_value::<Vec<T>>(data.clone()) {
        return Ok(list);
    }
    if let Some(obj) = data.as_object() {
        for key in keys {
            if let Some(v) = obj.get(*key) {
                if let Ok(list) = serde_json::from_value::<Vec<T>>(v.clone()) {
                    return Ok(list);
                }
            }
        }
    }
    // одиночный объект
    if let Ok(one) = serde_json::from_value::<T>(data.clone()) {
        return Ok(vec![one]);
    }
    Ok(Vec::new())
}

fn non_empty(s: String) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn local_timezone_hours() -> i32 {
    // web-trade шлёт локальный offset в часах; без chrono используем UTC=0 (upstream принимает).
    0
}

fn truncate(s: &str, n: usize) -> String {
    if s.len() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect()
    }
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn decode_plain_json() {
        let v = json!({"productList":[]});
        let got = decode_possibly_gzip_base64(&v).unwrap();
        assert_eq!(got, br#"{"productList":[]}"#);
    }

    #[test]
    fn decode_gzip_string() {
        let plain = br#"{"productList":[{"groupName":"Forex","symbolList":[{"symbol":"EURUSD","digits":5}]}]}"#;
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(plain).unwrap();
        let gz = enc.finish().unwrap();
        let encoded = B64.encode(gz);
        let v = Value::String(encoded);
        let got = decode_possibly_gzip_base64(&v).unwrap();
        let root: SymbolListRoot = serde_json::from_slice(&got).unwrap();
        assert_eq!(root.product_list.len(), 1);
        assert_eq!(root.product_list[0].group_name, "Forex");
        assert_eq!(root.product_list[0].symbol_list[0].symbol, "EURUSD");
    }

    #[test]
    fn map_kline_prefers_short() {
        let row = KlineApiRow {
            timestamp: FlexibleNumber(Some(1_700_000_000.0), Some("1700000000".into())),
            open: FlexibleNumber(Some(100.0), Some("100".into())),
            high: FlexibleNumber(Some(110.0), Some("110".into())),
            low: FlexibleNumber(Some(90.0), Some("90".into())),
            close: FlexibleNumber(Some(105.0), Some("105".into())),
            open_price: FlexibleNumber(Some(1.0), Some("1".into())),
            high_price: FlexibleNumber(Some(1.0), Some("1".into())),
            low_price: FlexibleNumber(Some(1.0), Some("1".into())),
            close_price: FlexibleNumber(Some(1.0), Some("1".into())),
            volume: FlexibleNumber(Some(10.0), Some("10".into())),
        };
        let c = map_kline_row(row).unwrap();
        assert_eq!(c.open, 100.0);
        assert_eq!(c.close, 105.0);
    }

    #[test]
    fn map_kline_millis() {
        let row = KlineApiRow {
            timestamp: FlexibleNumber(Some(1_700_000_000_000.0), Some("1700000000000".into())),
            open_price: FlexibleNumber(Some(2.0), Some("2".into())),
            high_price: FlexibleNumber(Some(2.0), Some("2".into())),
            low_price: FlexibleNumber(Some(2.0), Some("2".into())),
            close_price: FlexibleNumber(Some(2.0), Some("2".into())),
            ..Default::default()
        };
        let c = map_kline_row(row).unwrap();
        assert_eq!(c.time, 1_700_000_000);
    }
}
