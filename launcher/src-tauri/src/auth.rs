//! 微软登录（OAuth 2.0 设备码 → Xbox Live → XSTS → Minecraft Services）。
//!
//! Client ID 解析顺序：环境变量 `NEXTSTATION_MS_CLIENT_ID` → `config.toml [auth]` → 内置值。
//! 令牌只落本机：`data/runtime/ms-tokens.bin`，DPAPI 加密。

use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_CLIENT_ID: &str = "b01eb5f2-13ee-4205-ba09-cca8b3404cd5";
const SCOPE: &str = "XboxLive.signin offline_access";
const DEVICE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCodeInfo {
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct PendingDevice {
    pub device_code: String,
    pub client_id: String,
    pub expires_at: Instant,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PollResult {
    /// pending | slow_down | done | error
    pub state: String,
    pub account: Option<crate::accounts::Account>,
    /// 机器可读错误码，前端映射文案
    pub code: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct StoredToken {
    refresh: String,
    access: String,
    not_after: i64,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn http() -> Result<reqwest::blocking::Client, String> {
    crate::netproxy::apply(reqwest::blocking::Client::builder())
        .timeout(Duration::from_secs(30))
        .user_agent("NextStationLauncher/0.1")
        .build()
        .map_err(|err| err.to_string())
}

/// 只用来拼 `application/x-www-form-urlencoded` 请求体。
/// reqwest 的 `form()` 要额外开 `form` feature（会多拉 serde_urlencoded），这里自己编。
fn form_body(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", url_encode(key), url_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn url_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// 环境变量 > 配置 > 内置。
pub fn client_id(root: &Path) -> Result<String, String> {
    if let Ok(value) = std::env::var("NEXTSTATION_MS_CLIENT_ID") {
        let value = value.trim();
        if !value.is_empty() {
            return Ok(value.to_string());
        }
    }
    let config = crate::config::load(root);
    let value = config.auth.microsoft_client_id.trim();
    if !value.is_empty() {
        return Ok(value.to_string());
    }
    if DEFAULT_CLIENT_ID.trim().is_empty() {
        return Err("noClientId".to_string());
    }
    Ok(DEFAULT_CLIENT_ID.to_string())
}

pub fn device_start(root: &Path) -> Result<(DeviceCodeInfo, PendingDevice), String> {
    let client_id = client_id(root)?;
    let body = form_body(&[("client_id", client_id.as_str()), ("scope", SCOPE)]);
    let response = http()?
        .post(DEVICE_URL)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body)
        .send()
        .map_err(|err| format!("deviceCode: {err}"))?;
    let status = response.status();
    let text = response.text().map_err(|err| err.to_string())?;
    let json: Value =
        serde_json::from_str(&text).map_err(|err| format!("deviceCodeJson: {err}"))?;
    if !status.is_success() {
        return Err(format!(
            "deviceCode {}: {}",
            status.as_u16(),
            json.get("error_description")
                .and_then(Value::as_str)
                .unwrap_or(&text)
        ));
    }
    let device_code = json
        .get("device_code")
        .and_then(Value::as_str)
        .ok_or("deviceCode missing")?
        .to_string();
    let expires_in = json
        .get("expires_in")
        .and_then(Value::as_u64)
        .unwrap_or(900);
    let interval = json.get("interval").and_then(Value::as_u64).unwrap_or(5);
    let info = DeviceCodeInfo {
        user_code: json
            .get("user_code")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        verification_uri: json
            .get("verification_uri")
            .and_then(Value::as_str)
            .unwrap_or("https://www.microsoft.com/link")
            .to_string(),
        expires_in,
        interval,
        message: json
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    };
    let pending = PendingDevice {
        device_code,
        client_id,
        expires_at: Instant::now() + Duration::from_secs(expires_in),
    };
    Ok((info, pending))
}

pub fn device_poll(root: &Path, pending: &PendingDevice) -> Result<PollResult, String> {
    if Instant::now() >= pending.expires_at {
        return Ok(PollResult {
            state: "error".into(),
            account: None,
            code: Some("expired".into()),
            detail: Some("设备码已过期".into()),
        });
    }
    let body = form_body(&[
        (
            "grant_type",
            "urn:ietf:params:oauth:grant-type:device_code",
        ),
        ("client_id", pending.client_id.as_str()),
        ("device_code", pending.device_code.as_str()),
    ]);
    let response = http()?
        .post(TOKEN_URL)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body)
        .send()
        .map_err(|err| format!("devicePoll: {err}"))?;
    let status = response.status();
    let text = response.text().map_err(|err| err.to_string())?;
    let json: Value = serde_json::from_str(&text).unwrap_or(Value::Null);

    if !status.is_success() {
        let error = json.get("error").and_then(Value::as_str).unwrap_or("");
        return Ok(match error {
            "authorization_pending" => PollResult {
                state: "pending".into(),
                account: None,
                code: None,
                detail: None,
            },
            "slow_down" => PollResult {
                state: "slow_down".into(),
                account: None,
                code: None,
                detail: None,
            },
            "expired_token" => PollResult {
                state: "error".into(),
                account: None,
                code: Some("expired".into()),
                detail: None,
            },
            "authorization_declined" => PollResult {
                state: "error".into(),
                account: None,
                code: Some("declined".into()),
                detail: None,
            },
            _ => PollResult {
                state: "error".into(),
                account: None,
                code: Some("device".into()),
                detail: Some(
                    json.get("error_description")
                        .and_then(Value::as_str)
                        .unwrap_or(&text)
                        .to_string(),
                ),
            },
        });
    }

    let ms_access = json
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or("token missing")?;
    let refresh = json
        .get("refresh_token")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    complete_login(root, ms_access, refresh)
}

fn complete_login(root: &Path, ms_access: &str, refresh: String) -> Result<PollResult, String> {
    let client = http()?;

    let xbl = client
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={ms_access}")
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .map_err(|err| format!("xbl: {err}"))?;
    if !xbl.status().is_success() {
        return Ok(error("xbl", xbl.text().unwrap_or_default()));
    }
    let xbl: Value = xbl.json().map_err(|err| err.to_string())?;
    let xbl_token = xbl
        .get("Token")
        .and_then(Value::as_str)
        .ok_or("xbl token missing")?;

    let xsts = client
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl_token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .map_err(|err| format!("xsts: {err}"))?;
    let xsts_status = xsts.status();
    let xsts_text = xsts.text().unwrap_or_default();
    if !xsts_status.is_success() {
        let body: Value = serde_json::from_str(&xsts_text).unwrap_or(Value::Null);
        let code = match body.get("XErr").and_then(Value::as_i64) {
            Some(2148916233) => "xboxNoAccount",
            Some(2148916238) => "xboxChild",
            Some(2148916235) => "xboxRegion",
            Some(2148916227) => "xboxBanned",
            _ => "xsts",
        };
        return Ok(error(code, xsts_text));
    }
    let xsts: Value = serde_json::from_str(&xsts_text).unwrap_or(Value::Null);
    let xsts_token = xsts
        .get("Token")
        .and_then(Value::as_str)
        .ok_or("xsts token missing")?;
    let uhs = xsts
        .get("DisplayClaims")
        .and_then(|claims| claims.get("xui"))
        .and_then(Value::as_array)
        .and_then(|list| list.first())
        .and_then(|item| item.get("uhs"))
        .and_then(Value::as_str)
        .ok_or("xsts uhs missing")?;

    let mc = client
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&json!({ "identityToken": format!("XBL3.0 x={uhs};{xsts_token}") }))
        .send()
        .map_err(|err| format!("mcLogin: {err}"))?;
    let mc_status = mc.status();
    let mc_text = mc.text().unwrap_or_default();
    if mc_status.as_u16() == 403 {
        return Ok(error("appNotApproved", mc_text));
    }
    if !mc_status.is_success() {
        return Ok(error("mcLogin", mc_text));
    }
    let mc: Value = serde_json::from_str(&mc_text).unwrap_or(Value::Null);
    let access = mc
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or("mc access missing")?;
    let expires_in = mc.get("expires_in").and_then(Value::as_u64).unwrap_or(86400);

    let profile = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .header("Authorization", format!("Bearer {access}"))
        .send()
        .map_err(|err| format!("profile: {err}"))?;
    let profile_status = profile.status();
    let profile_text = profile.text().unwrap_or_default();
    if profile_status.as_u16() == 404 {
        return Ok(error("noProfile", profile_text));
    }
    if !profile_status.is_success() {
        return Ok(error("profile", profile_text));
    }
    let profile: Value = serde_json::from_str(&profile_text).unwrap_or(Value::Null);
    let name = profile
        .get("name")
        .and_then(Value::as_str)
        .ok_or("profile name missing")?;
    let uuid = dashed_uuid(
        profile
            .get("id")
            .and_then(Value::as_str)
            .ok_or("profile id missing")?,
    );
    let (skin, cape) = skin_and_cape(&profile);

    let mut tokens = load_tokens(root);
    tokens.insert(
        format!("acc-ms-{uuid}"),
        StoredToken {
            refresh,
            access: access.to_string(),
            not_after: now_ms() + (expires_in as i64) * 1000,
        },
    );
    save_tokens(root, &tokens)?;
    let store = crate::accounts::upsert_microsoft(root, name, &uuid, skin, cape)?;
    let account = store
        .accounts
        .iter()
        .find(|account| account.uuid == uuid)
        .cloned();
    Ok(PollResult {
        state: "done".into(),
        account,
        code: None,
        detail: None,
    })
}

fn error(code: &str, detail: String) -> PollResult {
    PollResult {
        state: "error".into(),
        account: None,
        code: Some(code.to_string()),
        detail: Some(detail),
    }
}

fn dashed_uuid(id: &str) -> String {
    if id.len() != 32 {
        return id.to_string();
    }
    format!(
        "{}-{}-{}-{}-{}",
        &id[0..8],
        &id[8..12],
        &id[12..16],
        &id[16..20],
        &id[20..32]
    )
}

fn skin_and_cape(profile: &Value) -> (Value, Option<Value>) {
    let skins = profile.get("skins").and_then(Value::as_array);
    let active = skins
        .and_then(|list| {
            list.iter()
                .find(|skin| skin.get("state").and_then(Value::as_str) == Some("ACTIVE"))
        })
        .or_else(|| skins.and_then(|list| list.first()));
    let skin = match active {
        Some(skin) => {
            let model = match skin.get("variant").and_then(Value::as_str) {
                Some("slim") => "slim",
                _ => "classic",
            };
            json!({
                "kind": "asset",
                "url": skin.get("url").and_then(Value::as_str).unwrap_or(""),
                "model": model,
                "note": "Mojang"
            })
        }
        None => json!({ "kind": "default" }),
    };
    let cape = profile
        .get("capes")
        .and_then(Value::as_array)
        .and_then(|list| list.first())
        .map(|cape| {
            json!({
                "kind": "asset",
                "url": cape.get("url").and_then(Value::as_str).unwrap_or(""),
                "note": "Mojang"
            })
        });
    (skin, cape)
}

fn tokens_path(root: &Path) -> PathBuf {
    root.join("data/runtime/ms-tokens.bin")
}

fn load_tokens(root: &Path) -> HashMap<String, StoredToken> {
    let Ok(bytes) = std::fs::read(tokens_path(root)) else {
        return HashMap::new();
    };
    let Ok(plain) = crate::secrets::unprotect(&bytes) else {
        return HashMap::new();
    };
    serde_json::from_slice(&plain).unwrap_or_default()
}

fn save_tokens(root: &Path, tokens: &HashMap<String, StoredToken>) -> Result<(), String> {
    let plain = serde_json::to_vec(tokens).map_err(|err| err.to_string())?;
    let encrypted = crate::secrets::protect(&plain)?;
    crate::secrets::write_atomic(&tokens_path(root), &encrypted)
}

pub fn forget_token(root: &Path, account_id: &str) {
    let mut tokens = load_tokens(root);
    if tokens.remove(account_id).is_some() {
        let _ = save_tokens(root, &tokens);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dashed_uuid() {
        assert_eq!(
            dashed_uuid("3aefc78dce204041a27561b6f888e753"),
            "3aefc78d-ce20-4041-a275-61b6f888e753"
        );
        assert_eq!(dashed_uuid("short"), "short");
    }

    #[test]
    fn token_store_roundtrip() {
        let root = std::env::temp_dir().join(format!("ns-auth-{}", now_ms()));
        let mut tokens = HashMap::new();
        tokens.insert(
            "acc-ms-test".to_string(),
            StoredToken {
                refresh: "r".into(),
                access: "a".into(),
                not_after: 123,
            },
        );
        save_tokens(&root, &tokens).unwrap();
        let loaded = load_tokens(&root);
        assert_eq!(loaded["acc-ms-test"].not_after, 123);
        let _ = std::fs::remove_dir_all(&root);
    }
}
