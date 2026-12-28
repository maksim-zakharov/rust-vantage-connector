//! Публичный [`VantageClient`].

use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use parking_lot::RwLock;
use serde_json::Value;
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::config::VantageConfig;
use crate::constants::{
    kline_channel_from_tf, resolve_api_symbol, DEFAULT_WS_VERSION, QUOTE_SYMBOLS,
};
use crate::error::{Error, Result};
use crate::models::{
    AccountDetail, Candle, Order, Position, Session, SymbolDetail, SymbolListItem, TickerInfo,
    TradeAccount, WsCandle, WsQuote,
};
use crate::portal::{portal_login, session_from_portal, PortalLoginResult};
use crate::rest::RestClient;
use crate::ws::{build_subscribe_op, parse_upstream_message};

/// Клиент Vantage Web Trading.
pub struct VantageClient {
    cfg: VantageConfig,
    rest: Arc<RestClient>,
    quotes: RwLock<std::collections::HashMap<String, WsQuote>>,
}

impl VantageClient {
    /// Новый клиент.
    pub fn new(cfg: VantageConfig) -> Result<Self> {
        let rest = Arc::new(RestClient::new(&cfg)?);
        Ok(Self {
            cfg,
            rest,
            quotes: RwLock::new(std::collections::HashMap::new()),
        })
    }

    /// Текущая сессия.
    pub fn session(&self) -> Session {
        self.rest.session()
    }

    /// Portal login (email/password) → userToken / crmUserId.
    pub async fn portal_login(&self) -> Result<PortalLoginResult> {
        if !self.cfg.has_portal_credentials() {
            return Err(Error::MissingPortalCredentials);
        }
        let result = portal_login(
            &self.cfg.endpoint.portal_base,
            &self.cfg.email,
            &self.cfg.password,
        )
        .await?;
        let mut session = session_from_portal(&result);
        // сохранить account/token если уже были в конфиге
        let prev = self.rest.session();
        if session.account_id.is_empty() {
            session.account_id = prev.account_id;
        }
        if session.trade_token.is_empty() {
            session.trade_token = prev.trade_token;
        }
        self.rest.set_session(session);
        Ok(result)
    }

    /// Полный логин: portal (email/password) → listAccount → account/login → trade-token.
    ///
    /// Приоритет:
    /// 1. email/password → HTTP portal (`to_login`);
    /// 2. готовый `user_token` (браузерный логин / cookie xtoken / fallback после WAF);
    /// 3. уже залитая торговая сессия.
    ///
    /// В li-screener пароль идёт через WebView2 → сюда передаётся уже `user_token`
    /// (без password), чтобы не биться о FEC/WAF.
    pub async fn login(&self) -> Result<Session> {
        if self.cfg.has_portal_credentials() {
            match self.portal_login().await {
                Ok(_) => {}
                Err(portal_err) => {
                    if !self.cfg.user_token.trim().is_empty() {
                        tracing::warn!(
                            "portal login не удался ({portal_err}); используем user_token"
                        );
                        self.apply_user_token_from_cfg();
                    } else {
                        return Err(portal_err);
                    }
                }
            }
        } else if !self.cfg.user_token.trim().is_empty() {
            self.apply_user_token_from_cfg();
        }

        // Живой trade-token: не открываем portal и не зовём account/login повторно.
        {
            let existing = self.rest.session();
            if !existing.account_id.trim().is_empty()
                && !existing.crm_user_id.trim().is_empty()
                && !existing.trade_token.trim().is_empty()
                && self.account_detail().await.is_ok()
            {
                return Ok(self.rest.session());
            }
        }

        let mut session = self.rest.session();
        if session.user_token.trim().is_empty() {
            return Err(Error::MissingUserToken);
        }

        if session.account_id.trim().is_empty() {
            let accounts = self.rest.list_accounts().await?;
            let pick = accounts
                .into_iter()
                .find(|a| !a.account.trim().is_empty())
                .ok_or_else(|| Error::protocol("listAccount: пустой список счетов"))?;
            session.account_id = pick.account;
            if let Some(sid) = pick.server_id {
                session.server_id = Some(sid);
            }
            self.rest.set_session(session.clone());
        }

        if session.crm_user_id.trim().is_empty() {
            return Err(Error::protocol(
                "login: пустой crmUserId — задайте VANTAGE_CRM_USER_ID или portal login",
            ));
        }

        let token = self.rest.account_login(&session.user_token).await?;
        let mut s = self.rest.session();
        s.trade_token = token;
        if s.account_id.is_empty() {
            s.account_id = self.cfg.account_id.clone();
        }
        self.rest.set_session(s.clone());
        Ok(s)
    }

    /// Задать сессию вручную.
    pub fn set_session(&self, session: Session) {
        self.rest.set_session(session);
    }

    fn apply_user_token_from_cfg(&self) {
        let mut s = self.rest.session();
        s.user_token = self.cfg.user_token.clone();
        if let Some(sub) = crate::portal::jwt_sub(&s.user_token) {
            s.crm_user_id = sub;
        } else if s.crm_user_id.is_empty() {
            s.crm_user_id = self.cfg.crm_user_id.clone();
        }
        self.rest.set_session(s);
    }

    /// Каталог символов.
    pub async fn symbol_list(&self) -> Result<Vec<SymbolListItem>> {
        self.rest.get_symbol_list().await
    }

    /// Детали символа (swap/margin).
    pub async fn symbol_detail(&self, symbol: &str) -> Result<Option<SymbolDetail>> {
        self.rest.get_symbol_detail(symbol).await
    }

    /// История свечей.
    pub async fn candles(
        &self,
        symbol: &str,
        from_sec: i64,
        to_sec: i64,
        tf: &str,
    ) -> Result<Vec<Candle>> {
        self.rest.get_candles(symbol, from_sec, to_sec, tf).await
    }

    /// Тикеры TradeFi (каталог ∩ QuoteSymbols + bid/ask из getList / snapshot).
    pub async fn tickers(&self) -> Result<Vec<TickerInfo>> {
        let list = self.rest.get_symbol_list().await?;
        let snap = self.quotes.read().clone();
        let mut out = Vec::new();
        for item in list {
            let known = QUOTE_SYMBOLS
                .iter()
                .any(|s| s.eq_ignore_ascii_case(&item.symbol));
            if !known {
                continue;
            }
            let mut bid = item.bid;
            let mut ask = item.ask;
            let mut last = item.last;
            if let Some(q) = snap.get(&item.symbol) {
                if q.bid > 0.0 {
                    bid = q.bid;
                }
                if q.ask > 0.0 {
                    ask = q.ask;
                }
                if q.price > 0.0 {
                    last = q.price;
                }
            }
            out.push(TickerInfo {
                symbol: item.symbol.clone(),
                contract: item.symbol,
                last,
                bid,
                ask,
            });
        }
        Ok(out)
    }

    /// Детали счёта.
    pub async fn account_detail(&self) -> Result<AccountDetail> {
        self.rest.get_account_detail().await
    }

    /// Список счетов.
    pub async fn list_accounts(&self) -> Result<Vec<TradeAccount>> {
        self.rest.list_accounts().await
    }

    /// Открытые позиции.
    pub async fn positions(&self) -> Result<Vec<Position>> {
        self.rest.get_positions().await
    }

    /// Ордера.
    pub async fn orders(&self) -> Result<Vec<Order>> {
        self.rest.get_orders().await
    }

    /// Logout торговой сессии.
    pub async fn logout(&self) -> Result<()> {
        self.rest.account_logout().await
    }

    /// Snapshot котировок из WS-кэша.
    pub fn snapshot_quotes(&self) -> Vec<WsQuote> {
        self.quotes.read().values().cloned().collect()
    }

    /// Подписка на quotes через public WSS (канал обновлений).
    pub async fn subscribe_quotes(
        &self,
        symbols: &[String],
    ) -> Result<mpsc::UnboundedReceiver<WsQuote>> {
        let (tx, rx) = mpsc::unbounded_channel();
        let ws_url = ensure_ws_query(&self.cfg.endpoint.ws_public, self.cfg.endpoint.server_id);
        let server_id = self.cfg.endpoint.server_id;
        let syms: Vec<String> = symbols
            .iter()
            .map(|s| resolve_api_symbol(s))
            .filter(|s| !s.is_empty())
            .collect();
        let quotes_task = Arc::new(RwLock::new(
            std::collections::HashMap::<String, WsQuote>::new(),
        ));
        tokio::spawn(async move {
            if let Err(e) = run_public_ws(ws_url, server_id, syms, None, tx, quotes_task).await {
                tracing::warn!("vantage public ws: {e}");
            }
        });
        Ok(rx)
    }

    /// Один снимок: dial → subscribe market → ждать N quotes → close.
    pub async fn fetch_quotes_once(
        &self,
        symbols: &[String],
        wait: std::time::Duration,
    ) -> Result<Vec<WsQuote>> {
        let ws_url = ensure_ws_query(&self.cfg.endpoint.ws_public, self.cfg.endpoint.server_id);
        let server_id = self.cfg.endpoint.server_id;
        let syms: Vec<String> = symbols
            .iter()
            .map(|s| resolve_api_symbol(s))
            .filter(|s| !s.is_empty())
            .collect();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let quotes = Arc::new(RwLock::new(std::collections::HashMap::new()));
        let quotes_task = quotes.clone();
        let handle = tokio::spawn(async move {
            let _ = run_public_ws(ws_url, server_id, syms, None, tx, quotes_task).await;
        });
        tokio::time::sleep(wait).await;
        handle.abort();
        let mut out = Vec::new();
        while let Ok(q) = rx.try_recv() {
            self.quotes.write().insert(q.symbol.clone(), q.clone());
            out.push(q);
        }
        // also from map
        if out.is_empty() {
            out = quotes.read().values().cloned().collect();
            for q in &out {
                self.quotes.write().insert(q.symbol.clone(), q.clone());
            }
        }
        Ok(out)
    }

    /// Открыть позицию (нужен feature `trade` у вызывающего для осознанности).
    pub async fn open_position(&self, data: Value) -> Result<Value> {
        self.rest.open_position(data).await
    }

    /// Pending order.
    pub async fn create_pending_order(&self, data: Value) -> Result<Value> {
        self.rest.create_pending_order(data).await
    }

    /// Close positions.
    pub async fn close_positions(&self, data: Value) -> Result<Value> {
        self.rest.close_positions(data).await
    }

    /// Cancel orders.
    pub async fn cancel_orders(&self, data: Value) -> Result<Value> {
        self.rest.cancel_orders(data).await
    }
}

fn ensure_ws_query(ws_url: &str, server_id: i32) -> String {
    let mut u = match url::Url::parse(ws_url) {
        Ok(u) => u,
        Err(_) => return ws_url.to_string(),
    };
    let has_server = u.query_pairs().any(|(k, _)| k == "serverId");
    let has_v = u.query_pairs().any(|(k, _)| k == "ws_v");
    {
        let mut q = u.query_pairs_mut();
        if !has_server {
            q.append_pair("serverId", &server_id.to_string());
        }
        if !has_v {
            q.append_pair("ws_v", DEFAULT_WS_VERSION);
        }
    }
    u.to_string()
}

async fn run_public_ws(
    ws_url: String,
    server_id: i32,
    symbols: Vec<String>,
    candle: Option<(String, String)>,
    tx: mpsc::UnboundedSender<WsQuote>,
    quotes: Arc<RwLock<std::collections::HashMap<String, WsQuote>>>,
) -> Result<()> {
    let (ws, _) = connect_async(&ws_url)
        .await
        .map_err(|e| Error::ws(e.to_string()))?;
    let (mut write, mut read) = ws.split();
    if !symbols.is_empty() {
        let refs: Vec<&str> = symbols.iter().map(|s| s.as_str()).collect();
        let op = build_subscribe_op("subscribe", "market", &refs, server_id);
        write
            .send(Message::Text(op.into()))
            .await
            .map_err(|e| Error::ws(e.to_string()))?;
    }
    if let Some((sym, tf)) = candle {
        if let Some(ch) = kline_channel_from_tf(&tf) {
            let op = build_subscribe_op("subscribe", &ch, &[sym.as_str()], server_id);
            write
                .send(Message::Text(op.into()))
                .await
                .map_err(|e| Error::ws(e.to_string()))?;
        }
    }
    while let Some(msg) = read.next().await {
        let msg = msg.map_err(|e| Error::ws(e.to_string()))?;
        let raw = match msg {
            Message::Text(t) => t.as_bytes().to_vec(),
            Message::Binary(b) => b.to_vec(),
            Message::Close(_) => break,
            _ => continue,
        };
        let parsed = parse_upstream_message(&raw);
        for q in parsed.quotes {
            quotes.write().insert(q.symbol.clone(), q.clone());
            let _ = tx.send(q);
        }
        let _candles: Vec<WsCandle> = parsed.candles;
    }
    Ok(())
}
