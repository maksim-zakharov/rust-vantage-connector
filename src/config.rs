//! Конфиг клиента Vantage.

use crate::constants::{
    DEFAULT_API_BASE_APAC, DEFAULT_API_BASE_MAIKAI, DEFAULT_PORTAL_BASE_APAC, DEFAULT_SERVER_ID,
    DEFAULT_WS_PRIVATE_APAC, DEFAULT_WS_PUBLIC_APAC, DEFAULT_WS_PUBLIC_MAIKAI,
};

/// Хосты REST / WS / portal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VantageEndpoint {
    /// REST base (`https://host:18008`).
    pub api_base: String,
    /// Public WSS.
    pub ws_public: String,
    /// Private WSS.
    pub ws_private: String,
    /// Client Portal base (`https://secure…`).
    pub portal_base: String,
    /// serverId.
    pub server_id: i32,
}

impl VantageEndpoint {
    /// Пресет APAC (бандл web-trade).
    pub fn apac() -> Self {
        Self {
            api_base: DEFAULT_API_BASE_APAC.into(),
            ws_public: DEFAULT_WS_PUBLIC_APAC.into(),
            ws_private: DEFAULT_WS_PRIVATE_APAC.into(),
            portal_base: DEFAULT_PORTAL_BASE_APAC.into(),
            server_id: DEFAULT_SERVER_ID,
        }
    }

    /// Пресет legacy maikaihonua (Go crypto-signals-bot).
    pub fn maikaihonua() -> Self {
        Self {
            api_base: DEFAULT_API_BASE_MAIKAI.into(),
            ws_public: DEFAULT_WS_PUBLIC_MAIKAI.into(),
            ws_private: DEFAULT_WS_PUBLIC_MAIKAI.replace("/public", "/private"),
            portal_base: DEFAULT_PORTAL_BASE_APAC.into(),
            server_id: DEFAULT_SERVER_ID,
        }
    }

    /// Произвольный endpoint.
    pub fn new(api_base: impl Into<String>, ws_public: impl Into<String>, server_id: i32) -> Self {
        let api_base = api_base.into().trim_end_matches('/').to_string();
        let ws_public = ws_public.into();
        let ws_private = ws_public.replace("/public", "/private");
        Self {
            api_base,
            ws_public,
            ws_private,
            portal_base: DEFAULT_PORTAL_BASE_APAC.into(),
            server_id,
        }
    }

    /// Задать portal base.
    pub fn with_portal_base(mut self, portal: impl Into<String>) -> Self {
        self.portal_base = portal.into().trim_end_matches('/').to_string();
        self
    }

    /// Задать private WS.
    pub fn with_ws_private(mut self, url: impl Into<String>) -> Self {
        self.ws_private = url.into();
        self
    }
}

/// Конфигурация клиента.
#[derive(Debug, Clone)]
pub struct VantageConfig {
    /// Endpoint.
    pub endpoint: VantageEndpoint,
    /// Email portal (опционально).
    pub email: String,
    /// Password portal (опционально).
    pub password: String,
    /// CRM user id.
    pub crm_user_id: String,
    /// Portal userToken / xtoken.
    pub user_token: String,
    /// Trading account id.
    pub account_id: String,
    /// trade-token.
    pub trade_token: String,
}

impl VantageConfig {
    /// Конфиг с endpoint (без сессии).
    pub fn new(endpoint: VantageEndpoint) -> Self {
        Self {
            endpoint,
            email: String::new(),
            password: String::new(),
            crm_user_id: String::new(),
            user_token: String::new(),
            account_id: String::new(),
            trade_token: String::new(),
        }
    }

    /// Email/password Client Portal.
    pub fn with_portal_credentials(
        mut self,
        email: impl Into<String>,
        password: impl Into<String>,
    ) -> Self {
        self.email = email.into();
        self.password = password.into();
        self
    }

    /// Готовая торговая сессия.
    pub fn with_session(
        mut self,
        account_id: impl Into<String>,
        crm_user_id: impl Into<String>,
        trade_token: impl Into<String>,
    ) -> Self {
        self.account_id = account_id.into();
        self.crm_user_id = crm_user_id.into();
        self.trade_token = trade_token.into();
        self
    }

    /// Portal userToken.
    pub fn with_user_token(mut self, token: impl Into<String>) -> Self {
        self.user_token = token.into();
        self
    }

    /// CRM user id (после portal / из cookie `user`).
    pub fn with_crm_user_id(mut self, crm_user_id: impl Into<String>) -> Self {
        self.crm_user_id = crm_user_id.into();
        self
    }

    /// Есть торговая сессия.
    pub fn has_session(&self) -> bool {
        !self.account_id.trim().is_empty()
            && !self.crm_user_id.trim().is_empty()
            && !self.trade_token.trim().is_empty()
    }

    /// Есть portal credentials.
    pub fn has_portal_credentials(&self) -> bool {
        !self.email.trim().is_empty() && !self.password.trim().is_empty()
    }
}
