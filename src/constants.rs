//! Константы протокола Vantage / Hytech (VAU).

/// Публичный WSS (legacy Go / maikaihonua).
pub const DEFAULT_WS_PUBLIC_MAIKAI: &str = "wss://appv2.nv.maikaihonua.com:18008/ws/v2/public";
/// REST base (legacy Go).
pub const DEFAULT_API_BASE_MAIKAI: &str = "https://appv2.nv.maikaihonua.com:18008";

/// Публичный WSS (APAC web-trade bundle).
pub const DEFAULT_WS_PUBLIC_APAC: &str = "wss://appv2.nv.globalvtgtechfx.com:18008/ws/v2/public";
/// Private WSS (APAC).
pub const DEFAULT_WS_PRIVATE_APAC: &str = "wss://appv2.nv.globalvtgtechfx.com:18008/ws/v2/private";
/// REST base (APAC).
pub const DEFAULT_API_BASE_APAC: &str = "https://appv2.nv.globalvtgtechfx.com:18008";
/// Client Portal APAC.
pub const DEFAULT_PORTAL_BASE_APAC: &str = "https://secure.vantagemarketapac.com";

/// Default serverId.
pub const DEFAULT_SERVER_ID: i32 = 401;
/// ws_v query.
pub const DEFAULT_WS_VERSION: &str = "0.0.10";

/// Header product.
pub const API_PRODUCT: &str = "VAU";
/// Header model.
pub const API_MODEL: &str = "browser";
/// Header systemType.
pub const API_SYSTEM_TYPE: &str = "web";
/// IP в подписи (как у web-trade).
pub const API_IP: &str = "127.0.0.1";
/// MD5 sign key из бандла.
pub const API_SIGN_KEY: &str = "1457929724SJHKJ1590405016hytech";
/// HMAC key для X-User-Id.
pub const API_X_USER_HMAC_KEY: &str = "6f94bea21a013e1b";
/// body.source = PC.
pub const API_SOURCE_PC: i32 = 3011;
/// Размер страницы kline.
pub const KLINE_PAGE_SIZE: i32 = 999;
/// Лимит страниц history.
pub const KLINE_MAX_PAGES: usize = 120;

/// Каталог TradeFi-символов (реальные id getList).
pub const QUOTE_SYMBOLS: &[&str] = &[
    "XAUUSD", "XAGUSD", "XAUEUR", "XPTUSD", "XPDUSD", "EURUSD", "USDCNH", "CL-OIL", "UKOUSD",
    "NG-C", "NAS100", "SP500", "HK50",
];

/// Нормализует тикер TradeFi / CEX → символ Vantage.
pub fn resolve_api_symbol(ticker: &str) -> String {
    let t = ticker.trim();
    if t.is_empty() {
        return String::new();
    }
    if let Some(alias) = cex_alias(t) {
        return alias.to_string();
    }
    let upper = t.to_uppercase();
    if let Some(alias) = cex_alias(&upper) {
        return alias.to_string();
    }
    for s in QUOTE_SYMBOLS {
        if s.eq_ignore_ascii_case(t) {
            return (*s).to_string();
        }
    }
    upper
}

fn cex_alias(t: &str) -> Option<&'static str> {
    Some(match t {
        "GOLD" | "XAU" | "PAXG" | "XAUT" | "xyz:GOLD" | "NCCOGOLD2USD" | "XAUUSD" => "XAUUSD",
        "SILVER" | "XAG" | "xyz:SILVER" | "NCCOXAG2USD" | "XAGUSD" => "XAGUSD",
        "BRENT" | "BRN" | "XBRUSD" | "UKOUSD" => "UKOUSD",
        "WTI" | "OIL" | "XTI" | "XTIUSD" | "USOIL" | "CL" | "CL-OIL" => "CL-OIL",
        "NATGAS" | "NG" | "NGAS" | "XNG" | "NG-C" => "NG-C",
        "XPT" | "PLATINUM" | "XPTUSD" => "XPTUSD",
        "XPD" | "PALLADIUM" | "XPDUSD" => "XPDUSD",
        "NAS100" => "NAS100",
        "SPX500" | "SPY" | "US500" | "SP500" => "SP500",
        "HK50" => "HK50",
        "EUR" | "EURUSD" => "EURUSD",
        "USDCNH" => "USDCNH",
        "XAUEUR" => "XAUEUR",
        _ => return None,
    })
}

/// TF фронта → канал `kline-15m`.
pub fn kline_channel_from_tf(tf: &str) -> Option<String> {
    let normalized = tf.trim().to_lowercase();
    match normalized.as_str() {
        "d" | "1d" | "86400" => return Some("kline-1d".into()),
        "w" | "1w" => return Some("kline-1w".into()),
        "m" | "1mo" | "1month" => return Some("kline-1M".into()),
        _ => {}
    }
    if let Some(num) = normalized
        .strip_suffix("min")
        .or_else(|| normalized.strip_suffix('m'))
    {
        if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
            return Some(format!("kline-{num}m"));
        }
    }
    if let Some(num) = normalized.strip_suffix('h') {
        if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
            return Some(format!("kline-{num}h"));
        }
    }
    let sec: i64 = normalized.parse().ok()?;
    let map_sec: &[(i64, &str)] = &[
        (60, "kline-1m"),
        (300, "kline-5m"),
        (900, "kline-15m"),
        (1800, "kline-30m"),
        (3600, "kline-1h"),
        (7200, "kline-2h"),
        (14400, "kline-4h"),
        (86400, "kline-1d"),
    ];
    if let Some((_, ch)) = map_sec.iter().find(|(s, _)| *s == sec) {
        return Some((*ch).into());
    }
    let map_min: &[(i64, &str)] = &[
        (1, "kline-1m"),
        (5, "kline-5m"),
        (15, "kline-15m"),
        (30, "kline-30m"),
        (60, "kline-1h"),
        (120, "kline-2h"),
        (240, "kline-4h"),
        (1440, "kline-1d"),
    ];
    map_min
        .iter()
        .find(|(m, _)| *m == sec)
        .map(|(_, ch)| (*ch).into())
}

/// `kline-15m` → `15m`.
pub fn tf_from_kline_channel(channel: &str) -> String {
    let ch = channel.trim();
    if ch.to_lowercase().starts_with("kline-") {
        ch["kline-".len()..].to_string()
    } else {
        String::new()
    }
}

/// TF → period (минуты) для `/api/kline/query`.
pub fn period_minutes_from_tf(tf: &str) -> Option<i32> {
    let ch = kline_channel_from_tf(tf)?;
    let key = ch.strip_prefix("kline-")?;
    Some(match key {
        "1m" => 1,
        "5m" => 5,
        "15m" => 15,
        "30m" => 30,
        "1h" => 60,
        "2h" => 120,
        "4h" => 240,
        "1d" => 1440,
        "1w" => 10080,
        "1M" => 43200,
        _ => return None,
    })
}

/// `wss://host:port/ws/...` → `https://host:port`.
pub fn rest_base_from_ws_url(ws_url: &str) -> Option<String> {
    let u = url::Url::parse(ws_url.trim()).ok()?;
    let host = u.host_str()?;
    let scheme = if u.scheme() == "ws" { "http" } else { "https" };
    let port = u.port().map(|p| format!(":{p}")).unwrap_or_default();
    Some(format!("{scheme}://{host}{port}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_minutes_cases() {
        let cases = [
            ("1m", 1),
            ("15m", 15),
            ("15", 15),
            ("900", 15),
            ("1h", 60),
            ("4h", 240),
            ("1d", 1440),
            ("86400", 1440),
            ("1w", 10080),
            ("1mo", 43200),
        ];
        for (tf, want) in cases {
            assert_eq!(period_minutes_from_tf(tf), Some(want), "tf={tf}");
        }
    }

    #[test]
    fn resolve_gold() {
        assert_eq!(resolve_api_symbol("GOLD"), "XAUUSD");
        assert_eq!(resolve_api_symbol("xauusd"), "XAUUSD");
    }

    #[test]
    fn rest_base_from_default_ws() {
        assert_eq!(
            rest_base_from_ws_url(DEFAULT_WS_PUBLIC_MAIKAI).as_deref(),
            Some(DEFAULT_API_BASE_MAIKAI)
        );
    }
}
