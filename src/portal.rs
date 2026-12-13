//! Client Portal login (email/password → userToken / crmUserId).
//!
//! Точные CRM-ручки зависят от регулятора; пробуем типичные Hytech/Vantage пути.
//! После успешного ответа ожидаем `xtoken` / `userToken` и `userId`.

use serde_json::{json, Value};

use crate::error::{Error, Result};
use crate::models::Session;

/// Результат portal login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortalLoginResult {
    /// CRM user id.
    pub crm_user_id: String,
    /// userToken / xtoken для `/api/trade/account/login`.
    pub user_token: String,
    /// Сырой JSON ответа (для отладки).
    pub raw: Value,
}

/// Логин в Client Portal.
pub async fn portal_login(
    portal_base: &str,
    email: &str,
    password: &str,
) -> Result<PortalLoginResult> {
    let email = email.trim();
    let password = password.trim();
    if email.is_empty() || password.is_empty() {
        return Err(Error::MissingPortalCredentials);
    }
    let base = portal_base.trim_end_matches('/');
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .cookie_store(true)
        .build()?;

    // Кандидаты путей CRM (Hytech client portal).
    let candidates: &[(&str, Value)] = &[
        (
            "/api/user/login",
            json!({ "email": email, "password": password, "userName": email }),
        ),
        (
            "/api/auth/login",
            json!({ "email": email, "password": password, "username": email }),
        ),
        (
            "/cp/api/user/login",
            json!({ "email": email, "password": password }),
        ),
        (
            "/api/v1/user/login",
            json!({ "email": email, "password": password }),
        ),
        (
            "/gateway/user/login",
            json!({
                "email": email,
                "password": password,
                "loginName": email,
                "type": 1
            }),
        ),
    ];

    let mut last_err = Error::protocol("portal login: нет подходящего endpoint");
    for (path, body) in candidates {
        let url = format!("{base}{path}");
        let resp = match http
            .post(&url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .header("Origin", base)
            .header("Referer", format!("{base}/login"))
            .json(body)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                last_err = Error::from(e);
                continue;
            }
        };
        let status = resp.status().as_u16();
        let bytes = resp.bytes().await.unwrap_or_default();
        if !(200..300).contains(&status) {
            last_err = Error::Http {
                status,
                body: String::from_utf8_lossy(&bytes).chars().take(200).collect(),
            };
            continue;
        }
        let Ok(raw) = serde_json::from_slice::<Value>(&bytes) else {
            last_err = Error::protocol(format!("portal {path}: не JSON"));
            continue;
        };
        if let Some(parsed) = extract_portal_session(&raw) {
            return Ok(PortalLoginResult {
                crm_user_id: parsed.0,
                user_token: parsed.1,
                raw,
            });
        }
        last_err = Error::protocol(format!(
            "portal {path}: ответ без userToken/userId: {}",
            raw.to_string().chars().take(180).collect::<String>()
        ));
    }
    Err(last_err)
}

/// Применить portal-результат к сессии (без trade-token).
pub fn session_from_portal(result: &PortalLoginResult) -> Session {
    Session {
        crm_user_id: result.crm_user_id.clone(),
        user_token: result.user_token.clone(),
        account_id: String::new(),
        trade_token: String::new(),
        server_id: None,
    }
}

fn extract_portal_session(raw: &Value) -> Option<(String, String)> {
    // envelope { code, data }
    let data = raw.get("data").unwrap_or(raw);
    let token = first_str(
        data,
        &[
            "token",
            "userToken",
            "xtoken",
            "accessToken",
            "access_token",
        ],
    )
    .or_else(|| first_str(raw, &["token", "userToken", "xtoken"]))?;
    let user_id = first_str(data, &["userId", "crmUserId", "user_id", "id", "uid"])
        .or_else(|| first_str(raw, &["userId", "crmUserId"]))
        .unwrap_or_default();
    // иногда user вложен
    let user_id = if user_id.is_empty() {
        data.get("user")
            .and_then(|u| first_str(u, &["userId", "id", "crmUserId"]))
            .unwrap_or_default()
    } else {
        user_id
    };
    if token.is_empty() {
        return None;
    }
    Some((user_id, token))
}

fn first_str(v: &Value, keys: &[&str]) -> Option<String> {
    let obj = v.as_object()?;
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(|x| x.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
        if let Some(n) = obj.get(*k).and_then(|x| x.as_i64()) {
            return Some(n.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_from_envelope() {
        let raw = json!({
            "code": 0,
            "data": { "userId": 10118298, "token": "abc-xtoken" }
        });
        let (uid, tok) = extract_portal_session(&raw).unwrap();
        assert_eq!(uid, "10118298");
        assert_eq!(tok, "abc-xtoken");
    }
}
