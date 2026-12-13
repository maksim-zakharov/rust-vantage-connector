//! MD5-подпись и HMAC X-User-Id (как web-trade / Go vantage).

use hmac::{Hmac, Mac};
use md5::{Digest, Md5};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// `MD5(ts+product+model+ip+uuid+signKey).toUpperCase()`.
pub fn build_request_sign(
    ts: i64,
    product: &str,
    model: &str,
    ip: &str,
    uuid: &str,
    sign_key: &str,
) -> String {
    let raw = format!("{ts}{product}{model}{ip}{uuid}{sign_key}");
    let digest = Md5::digest(raw.as_bytes());
    hex::encode(digest).to_uppercase()
}

/// `HMAC-SHA256(crmUserId, key).hex` → header `X-User-Id`.
pub fn build_x_user_id(crm_user_id: &str, key: &str) -> String {
    let mut mac =
        HmacSha256::new_from_slice(key.as_bytes()).expect("HMAC key length is valid for SHA-256");
    mac.update(crm_user_id.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

/// `accountId + crmUserId`.
pub fn build_request_id(account_id: &str, crm_user_id: &str) -> String {
    format!("{account_id}{crm_user_id}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{API_IP, API_MODEL, API_PRODUCT, API_SIGN_KEY, API_X_USER_HMAC_KEY};

    #[test]
    fn request_sign_vector() {
        let ts = 1_773_648_000_000_i64;
        let uuid = "11111111-2222-4333-8444-555555555555";
        let got = build_request_sign(ts, API_PRODUCT, API_MODEL, API_IP, uuid, API_SIGN_KEY);
        let raw = format!("{ts}{API_PRODUCT}{API_MODEL}{API_IP}{uuid}{API_SIGN_KEY}");
        let want = hex::encode(md5::Md5::digest(raw.as_bytes())).to_uppercase();
        assert_eq!(got, want);
        assert_eq!(got.len(), 32);
    }

    #[test]
    fn x_user_id_stable() {
        let crm = "10118298";
        let got = build_x_user_id(crm, API_X_USER_HMAC_KEY);
        assert_eq!(got.len(), 64);
        assert_eq!(build_x_user_id(crm, API_X_USER_HMAC_KEY), got);
    }

    #[test]
    fn request_id_concat() {
        assert_eq!(build_request_id("34456115", "10118298"), "3445611510118298");
    }
}
