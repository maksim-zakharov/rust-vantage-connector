//! Client Portal login (email/password → userToken / crmUserId).
//!
//! Реальный поток Hytech APAC:
//! 1. `POST /hgw/auth-api/login/customer/pc/to_login`
//!    — email в `rsa2.<hex PKCS1v15>`, password = MD5 hex, `loginMode: EMAILPASSWORD`
//! 2. при необходимости `POST .../issueToken` (`srcId` из `srcApplyAuthResp`)
//! 3. `crmUserId` из JWT `sub` (xtoken) или `getUserInfo`
//!
//! Non-browser HTTP часто режется FEC/WAF 403 и NECaptcha — тогда нужен
//! браузерный логин (Tauri webview / ручной xtoken).

use base64::Engine;
use md5::{Digest, Md5};
use rsa::pkcs8::DecodePublicKey;
use rsa::{Pkcs1v15Encrypt, RsaPublicKey};
use serde_json::{json, Value};

use crate::error::{Error, Result};
use crate::models::Session;

/// SPKI RSA public key (DER, base64) для шифрования email в portal login.
const PORTAL_RSA_SPKI_B64: &str = concat!(
    "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAorQj3VfsvaOwR1G+Ch4FF+",
    "GUQuaUabBuiTJ5S34k0j+TShENUwrCJoBh2U+rtJFQSSXpC4e8T4Hx3Z+4b72jwOt9",
    "p0CESfMdJ3S9jlC3fjPN735x8NpXQ5j2MyvrpFaL6mY+G8KIn/VNSVJQJffciR/h5GM",
    "PACRghj7t/bGpbAe6SemYZUXUALvhCES2dDT4aLiZvEx/ZZRMIUDpsRX68AD912SP+",
    "U1JF4A0HSw4UiPd4K2kG+pioiiEro4LnMF2QPXIIBu9HJOz6O5bakNfc6mpoSoNaIG",
    "GgT99IC9Ps0yvjfjTWjjTAWHWrDpchg5nTMpr9t35Ut7Q6mmbd0moqQIDAQAB"
);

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

/// Логин в Client Portal (email/password).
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
        .timeout(std::time::Duration::from_secs(45))
        .cookie_store(true)
        .user_agent(concat!(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) ",
            "AppleWebKit/537.36 (KHTML, like Gecko) ",
            "Chrome/131.0.0.0 Safari/537.36"
        ))
        .build()?;

    // Прогрев FEC-cookies (часто бесполезен без JS-challenge, но безвреден).
    let _ = http
        .get(format!("{base}/login"))
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await;

    let enc_email = rsa2_encrypt_email(email)?;
    let pwd_md5 = md5_hex(password);
    let utc = now_millis();
    let login_body = json!({
        "email": enc_email,
        "loginMode": "EMAILPASSWORD",
        "passwordLogin": pwd_md5,
        "utc": utc,
    });

    let login_url = format!("{base}/hgw/auth-api/login/customer/pc/to_login");
    let resp = http
        .post(&login_url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("Origin", base)
        .header("Referer", format!("{base}/login"))
        .json(&login_body)
        .send()
        .await?;
    let status = resp.status().as_u16();
    let bytes = resp.bytes().await.unwrap_or_default();
    if status == 403 || status == 406 {
        return Err(Error::protocol(format!(
            "portal to_login: HTTP {status} (FEC/WAF) — используйте браузерный логин (Tauri) или VANTAGE_USER_TOKEN"
        )));
    }
    if !(200..300).contains(&status) {
        return Err(Error::Http {
            status,
            body: String::from_utf8_lossy(&bytes).chars().take(240).collect(),
        });
    }
    let raw: Value = serde_json::from_slice(&bytes).map_err(|_| {
        Error::protocol(format!(
            "portal to_login: не JSON: {}",
            String::from_utf8_lossy(&bytes)
                .chars()
                .take(160)
                .collect::<String>()
        ))
    })?;
    ensure_api_ok(&raw, "to_login")?;

    let mut xtoken = extract_xtoken(&raw).unwrap_or_default();
    let data = raw.get("data").cloned().unwrap_or(Value::Null);

    if xtoken.is_empty() {
        if let Some(src) = data.get("srcApplyAuthResp") {
            let src_id = first_str(src, &["srcId"]).unwrap_or_default();
            if !src_id.is_empty() {
                let business = first_str(src, &["businessCode"]).unwrap_or_default();
                let issue_body = json!({
                    "userId": "",
                    "srcId": src_id,
                    "businessCode": business,
                });
                let issue_url = format!("{base}/hgw/auth-api/login/customer/issueToken");
                let issue_resp = http
                    .post(&issue_url)
                    .header("Content-Type", "application/json")
                    .header("Accept", "application/json")
                    .header("Origin", base)
                    .header("Referer", format!("{base}/login"))
                    .json(&issue_body)
                    .send()
                    .await?;
                let issue_status = issue_resp.status().as_u16();
                let issue_bytes = issue_resp.bytes().await.unwrap_or_default();
                if (200..300).contains(&issue_status) {
                    if let Ok(issue_raw) = serde_json::from_slice::<Value>(&issue_bytes) {
                        if let Some(t) = extract_xtoken(&issue_raw) {
                            xtoken = t;
                        }
                    }
                }
            }
        }
    }

    if xtoken.is_empty() {
        return Err(Error::protocol(format!(
            "portal to_login: нет xtoken: {}",
            raw.to_string().chars().take(200).collect::<String>()
        )));
    }

    let mut crm = jwt_sub(&xtoken).unwrap_or_default();
    if crm.is_empty() {
        crm = extract_user_id(&data).unwrap_or_default();
    }
    if crm.is_empty() {
        if let Ok(info) = get_user_info(&http, base, &xtoken).await {
            crm = extract_user_id(&info).unwrap_or_default();
            if crm.is_empty() {
                crm = info
                    .get("data")
                    .and_then(extract_user_id)
                    .unwrap_or_default();
            }
        }
    }

    Ok(PortalLoginResult {
        crm_user_id: crm,
        user_token: xtoken,
        raw,
    })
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

/// `rsa2.<hex>` для поля email.
pub fn rsa2_encrypt_email(email: &str) -> Result<String> {
    let der = base64::engine::general_purpose::STANDARD
        .decode(PORTAL_RSA_SPKI_B64)
        .map_err(|e| Error::protocol(format!("portal rsa key b64: {e}")))?;
    let key = RsaPublicKey::from_public_key_der(&der)
        .map_err(|e| Error::protocol(format!("portal rsa key: {e}")))?;
    let mut rng = rand::thread_rng();
    let enc = key
        .encrypt(&mut rng, Pkcs1v15Encrypt, email.as_bytes())
        .map_err(|e| Error::protocol(format!("portal rsa encrypt: {e}")))?;
    Ok(format!("rsa2.{}", hex::encode(enc)))
}

/// MD5 hex lowercase (как `passwordLogin` в portal).
pub fn md5_hex(password: &str) -> String {
    let digest = Md5::digest(password.as_bytes());
    hex::encode(digest)
}

/// JWT `sub` из xtoken (без проверки подписи).
pub fn jwt_sub(token: &str) -> Option<String> {
    let mid = token.split('.').nth(1)?;
    let padded = match mid.len() % 4 {
        0 => mid.to_string(),
        2 => format!("{mid}=="),
        3 => format!("{mid}="),
        _ => format!("{mid}==="),
    };
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(mid)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(&padded))
        .or_else(|_| base64::engine::general_purpose::STANDARD.decode(&padded))
        .ok()?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    first_str(&v, &["sub"])
}

async fn get_user_info(http: &reqwest::Client, base: &str, xtoken: &str) -> Result<Value> {
    let url = format!("{base}/hgw/auth-api/user/getUserInfo");
    let resp = http
        .get(&url)
        .header("Accept", "application/json")
        .header("Origin", base)
        .header("Referer", format!("{base}/"))
        .header("xtoken", xtoken)
        .header("token", xtoken)
        .send()
        .await?;
    let status = resp.status().as_u16();
    let bytes = resp.bytes().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(Error::Http {
            status,
            body: String::from_utf8_lossy(&bytes).chars().take(200).collect(),
        });
    }
    Ok(serde_json::from_slice(&bytes)?)
}

fn ensure_api_ok(raw: &Value, what: &str) -> Result<()> {
    let code = raw.get("code").and_then(|c| {
        c.as_i64()
            .or_else(|| c.as_str().and_then(|s| s.parse().ok()))
    });
    if let Some(code) = code {
        if code != 0 {
            let msg = raw
                .get("msg")
                .or_else(|| raw.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("error");
            return Err(Error::Api {
                code,
                msg: format!("{what}: {msg}"),
            });
        }
    }
    Ok(())
}

fn extract_xtoken(raw: &Value) -> Option<String> {
    let data = raw.get("data").unwrap_or(raw);
    first_str(
        data,
        &[
            "xtoken",
            "token",
            "userToken",
            "accessToken",
            "access_token",
        ],
    )
    .or_else(|| first_str(raw, &["xtoken", "token", "userToken"]))
}

fn extract_user_id(data: &Value) -> Option<String> {
    first_str(
        data,
        &[
            "userId",
            "userID",
            "crmUserId",
            "user_id",
            "id",
            "uid",
            "sub",
        ],
    )
    .or_else(|| {
        data.get("user")
            .and_then(|u| first_str(u, &["userId", "userID", "id", "crmUserId"]))
    })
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
        if let Some(n) = obj.get(*k).and_then(|x| x.as_u64()) {
            return Some(n.to_string());
        }
    }
    None
}

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_password_hex_len() {
        let h = md5_hex("secret");
        assert_eq!(h.len(), 32);
        assert!(h.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn rsa2_prefix_and_len() {
        let enc = rsa2_encrypt_email("user@example.com").unwrap();
        assert!(enc.starts_with("rsa2."));
        // 256-byte RSA-2048 ciphertext → 512 hex chars + prefix
        assert_eq!(enc.len(), 5 + 512);
    }

    #[test]
    fn jwt_sub_from_payload() {
        // header.payload.sig — payload {"sub":"10118298"}
        let payload =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"sub":"10118298"}"#);
        let token = format!("aaa.{payload}.bbb");
        assert_eq!(jwt_sub(&token).as_deref(), Some("10118298"));
    }

    #[test]
    fn extract_xtoken_envelope() {
        let raw = json!({
            "code": 0,
            "data": { "xtoken": "tok-abc", "userId": 10118298 }
        });
        assert_eq!(extract_xtoken(&raw).as_deref(), Some("tok-abc"));
        assert_eq!(
            extract_user_id(raw.get("data").unwrap()).as_deref(),
            Some("10118298")
        );
    }
}
