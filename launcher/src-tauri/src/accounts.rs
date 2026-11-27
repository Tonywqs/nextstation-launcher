//! 账号存储与离线账号。
//!
//! 只存元数据（`data/accounts.json`）；微软/第三方的令牌以后进 `data/secrets.bin`（DPAPI）。
//! 离线账号的 UUID 按 Minecraft 约定：`MD5("OfflinePlayer:<name>")` 取 v3。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

const STORE_FILE: &str = "data/accounts.json";
const COLORS: [&str; 6] = ["#4a7d5f", "#5a6d8a", "#6b7570", "#8a6a4a", "#7a5a7a", "#4a6a8a"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub name: String,
    /// microsoft | offline | authlib（第三方后续接入）
    pub kind: String,
    /// ok | expired
    pub status: String,
    pub uuid: String,
    pub email: String,
    pub color: String,
    pub last_checked_at: i64,
    pub skin: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cape: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountStore {
    #[serde(default = "store_version")]
    pub version: u32,
    #[serde(default)]
    pub selected: Option<String>,
    #[serde(default)]
    pub accounts: Vec<Account>,
}

fn store_version() -> u32 {
    1
}

impl Default for AccountStore {
    fn default() -> Self {
        Self {
            version: store_version(),
            selected: None,
            accounts: Vec::new(),
        }
    }
}

fn store_path(root: &Path) -> std::path::PathBuf {
    root.join(STORE_FILE)
}

pub fn load(root: &Path) -> AccountStore {
    let path = store_path(root);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return AccountStore::default(),
        Err(err) => {
            crate::log::warn("账号", &format!("读取 accounts.json 失败：{err}"), None);
            return AccountStore::default();
        }
    };
    match serde_json::from_slice::<AccountStore>(&bytes) {
        Ok(mut store) => {
            normalize(&mut store);
            store
        }
        Err(err) => {
            // F4：解析失败不许静默丢配置，先备份再重建。
            let backup = path.with_extension("json.bad");
            let _ = std::fs::rename(&path, &backup);
            crate::log::warn(
                "账号",
                &format!("accounts.json 解析失败（{err}），已备份到 {}", backup.display()),
                None,
            );
            AccountStore::default()
        }
    }
}

fn normalize(store: &mut AccountStore) {
    if let Some(selected) = &store.selected {
        if !store.accounts.iter().any(|account| &account.id == selected) {
            store.selected = store.accounts.first().map(|account| account.id.clone());
        }
    } else {
        store.selected = store.accounts.first().map(|account| account.id.clone());
    }
}

fn save(root: &Path, store: &AccountStore) -> Result<(), String> {
    let path = store_path(root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| format!("createDir: {err}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(store).map_err(|err| format!("serialize: {err}"))?;
    std::fs::write(&tmp, bytes).map_err(|err| format!("write: {err}"))?;
    std::fs::rename(&tmp, &path).map_err(|err| format!("rename: {err}"))?;
    Ok(())
}

/// 名字规则跟 PCL 对齐：非空、≤16 字符、不含英文引号与控制字符。
fn validate_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("nameEmpty");
    }
    if name.chars().count() > 16 {
        return Err("nameTooLong");
    }
    if name.contains('"') {
        return Err("nameQuote");
    }
    if name.chars().any(char::is_control) {
        return Err("nameControl");
    }
    Ok(name.to_string())
}

/// 离线 UUID：`MD5("OfflinePlayer:<name>")`，按 UUID v3 改写版本位与变体位。
pub fn offline_uuid(name: &str) -> String {
    let mut hash = md5(format!("OfflinePlayer:{name}").as_bytes());
    hash[6] = (hash[6] & 0x0f) | 0x30;
    hash[8] = (hash[8] & 0x3f) | 0x80;
    let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn color_for(name: &str) -> String {
    let sum: u32 = name.bytes().map(u32::from).sum();
    COLORS[(sum as usize) % COLORS.len()].to_string()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub fn add_offline(root: &Path, raw_name: &str) -> Result<AccountStore, String> {
    let name = validate_name(raw_name)?;
    let mut store = load(root);
    // 同名离线账号直接复用，避免点两次出现两个相同 UUID。
    if let Some(existing) = store
        .accounts
        .iter()
        .find(|account| account.kind == "offline" && account.name.eq_ignore_ascii_case(&name))
    {
        store.selected = Some(existing.id.clone());
        save(root, &store)?;
        return Ok(store);
    }
    let id = format!("acc-off-{}", now_ms());
    let account = Account {
        id: id.clone(),
        name: name.clone(),
        kind: "offline".to_string(),
        status: "ok".to_string(),
        uuid: offline_uuid(&name),
        email: String::new(),
        color: color_for(&name),
        last_checked_at: now_ms(),
        skin: json!({ "kind": "default" }),
        cape: None,
    };
    store.accounts.push(account);
    store.selected = Some(id);
    save(root, &store)?;
    Ok(store)
}

pub fn remove(root: &Path, id: &str) -> Result<AccountStore, String> {
    let mut store = load(root);
    store.accounts.retain(|account| account.id != id);
    if store.selected.as_deref() == Some(id) {
        store.selected = store.accounts.first().map(|account| account.id.clone());
    }
    save(root, &store)?;
    Ok(store)
}

pub fn select(root: &Path, id: &str) -> Result<AccountStore, String> {
    let mut store = load(root);
    if !store.accounts.iter().any(|account| account.id == id) {
        return Err("notFound".to_string());
    }
    store.selected = Some(id.to_string());
    save(root, &store)?;
    Ok(store)
}

pub fn set_skin(root: &Path, id: &str, data_url: &str) -> Result<AccountStore, String> {
    if !data_url.starts_with("data:image/") {
        return Err("badImage".to_string());
    }
    let mut store = load(root);
    let account = store
        .accounts
        .iter_mut()
        .find(|account| account.id == id)
        .ok_or_else(|| "notFound".to_string())?;
    account.skin = json!({ "kind": "upload", "dataUrl": data_url });
    save(root, &store)?;
    Ok(store)
}

/// 微软登录成功后写入/更新账号；同一 UUID 只保留一条。
pub fn upsert_microsoft(
    root: &Path,
    name: &str,
    uuid: &str,
    skin: Value,
    cape: Option<Value>,
) -> Result<AccountStore, String> {
    let mut store = load(root);
    let id = format!("acc-ms-{uuid}");
    if let Some(existing) = store
        .accounts
        .iter_mut()
        .find(|account| account.kind == "microsoft" && account.uuid == uuid)
    {
        existing.name = name.to_string();
        existing.status = "ok".to_string();
        existing.last_checked_at = now_ms();
        existing.skin = skin;
        existing.cape = cape;
        store.selected = Some(existing.id.clone());
    } else {
        store.accounts.push(Account {
            id: id.clone(),
            name: name.to_string(),
            kind: "microsoft".to_string(),
            status: "ok".to_string(),
            uuid: uuid.to_string(),
            email: String::new(),
            color: color_for(name),
            last_checked_at: now_ms(),
            skin,
            cape,
        });
        store.selected = Some(id);
    }
    save(root, &store)?;
    Ok(store)
}

// ---- MD5（RFC 1321），只服务离线 UUID，不引入新依赖 ----

fn md5(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20,
        5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6,
        10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: Vec<u32> = (0..64)
        .map(|index| ((index as f64 + 1.0).sin().abs() * 4_294_967_296.0) as u32)
        .collect();

    let mut message = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) =
        (0x6745_2301u32, 0xefcd_ab89u32, 0x98ba_dcfeu32, 0x1032_5476u32);
    for chunk in message.chunks(64) {
        let mut words = [0u32; 16];
        for (index, word) in words.iter_mut().enumerate() {
            *word = u32::from_le_bytes([
                chunk[index * 4],
                chunk[index * 4 + 1],
                chunk[index * 4 + 2],
                chunk[index * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for index in 0..64 {
            let (f, g) = match index {
                0..=15 => ((b & c) | (!b & d), index),
                16..=31 => ((d & b) | (!d & c), (5 * index + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * index + 5) % 16),
                _ => (c ^ (b | !d), (7 * index) % 16),
            };
            let f = f
                .wrapping_add(a)
                .wrapping_add(k[index])
                .wrapping_add(words[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[index]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn md5_matches_rfc_vectors() {
        assert_eq!(hex(&md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex(&md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            hex(&md5(b"message digest")),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
    }

    #[test]
    fn offline_uuid_matches_known_values() {
        assert_eq!(
            offline_uuid("Notch"),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
        assert_eq!(
            offline_uuid("Redstone_Tony"),
            "fac29809-d53b-309f-940e-9034dff15cad"
        );
    }

    #[test]
    fn name_rules_reject_bad_input() {
        assert_eq!(validate_name("  ").unwrap_err(), "nameEmpty");
        assert_eq!(validate_name(&"a".repeat(17)).unwrap_err(), "nameTooLong");
        assert_eq!(validate_name("a\"b").unwrap_err(), "nameQuote");
        assert_eq!(validate_name("a\u{7}b").unwrap_err(), "nameControl");
        assert_eq!(validate_name("  Tony  ").unwrap(), "Tony");
    }

    #[test]
    fn store_roundtrip_adds_and_removes() {
        let root = std::env::temp_dir().join(format!("ns-accounts-{}", now_ms()));
        let store = add_offline(&root, "OfflineOne").unwrap();
        assert_eq!(store.accounts.len(), 1);
        assert_eq!(store.selected, Some(store.accounts[0].id.clone()));
        let loaded = load(&root);
        assert_eq!(loaded.accounts[0].name, "OfflineOne");
        let store = remove(&root, &loaded.accounts[0].id).unwrap();
        assert!(store.accounts.is_empty());
        assert_eq!(store.selected, None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
