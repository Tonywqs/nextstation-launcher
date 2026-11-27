//! 对外 HTTP。只有一件事：校验 CurseForge Key 是否被官方 API 接受。
//!
//! 用 `reqwest` 的 blocking + native-tls：走 Windows 自带的 schannel 与证书库，
//! 不用打包证书，也不引 rustls。

use std::time::Duration;

const USER_AGENT: &str = "NextStation Launcher";

fn client() -> Result<reqwest::blocking::Client, String> {
    crate::netproxy::apply(reqwest::blocking::Client::builder())
        .timeout(Duration::from_secs(20))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| crate::log::err("netClient", e))
}

/// 调一次 CurseForge 的公开接口。200/2xx 视为这把 key 可用。
pub fn validate_cf_key(key: &str) -> Result<bool, String> {
    let resp = client()?
        .get("https://api.curseforge.com/v1/games/432")
        .header("x-api-key", key)
        .header("Accept", "application/json")
        .send()
        .map_err(|e| crate::log::err("netConnect", e))?;
    Ok(resp.status().is_success())
}

#[cfg(test)]
mod tests {
    /// 真机联网：假的 key 必须被拒（401），而不是报网络错误。
    /// 手动执行：`cargo test --lib invalid_key -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn invalid_key_is_rejected() {
        let ok = super::validate_cf_key("not-a-real-key").expect("请求本身应该成功");
        assert!(!ok, "假 key 不应该被接受");
    }
}
