use crate::PackError;

/// 归一化整合包内的相对路径。
///
/// 规则：反斜杠转正斜杠；丢掉空段与 `.`；拒绝 `..`、绝对路径、盘符、
/// 控制字符、NTFS 非法字符与保留设备名。返回的字符串只含正斜杠。
pub fn normalize(raw: &str) -> Result<String, PackError> {
    if raw.is_empty() {
        return Err(PackError::UnsafePath("empty path".into()));
    }
    if raw.chars().any(|c| c.is_control()) {
        return Err(PackError::UnsafePath(format!("control char in {raw:?}")));
    }
    let unified = raw.replace('\\', "/");
    if unified.starts_with('/') {
        return Err(PackError::UnsafePath(format!("absolute path: {raw}")));
    }
    // 盘符前缀（C:）与 NTFS 数据流（file:stream）一起挡掉。
    if unified.len() >= 2 && unified.as_bytes()[1] == b':' {
        return Err(PackError::UnsafePath(format!("drive or stream: {raw}")));
    }

    let mut parts: Vec<&str> = Vec::new();
    for part in unified.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(PackError::UnsafePath(format!("parent escape: {raw}")));
        }
        if part.len() > 255 {
            return Err(PackError::UnsafePath(format!("component too long: {raw}")));
        }
        if part.ends_with(' ') || part.ends_with('.') {
            return Err(PackError::UnsafePath(format!("trailing dot/space: {raw}")));
        }
        if part.contains([':', '*', '?', '"', '<', '>', '|']) {
            return Err(PackError::UnsafePath(format!("illegal char: {raw}")));
        }
        let stem = part.split('.').next().unwrap_or(part).to_ascii_uppercase();
        let reserved = matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL"
                | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
                | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
        );
        if reserved {
            return Err(PackError::UnsafePath(format!("reserved name: {raw}")));
        }
        parts.push(part);
    }

    if parts.is_empty() {
        return Err(PackError::UnsafePath(format!("no component: {raw}")));
    }
    let joined = parts.join("/");
    if joined.len() > 1024 {
        return Err(PackError::UnsafePath("path too long".into()));
    }
    Ok(joined)
}

/// 把前缀和 zip 条目名对齐：`overrides/x` 匹配 `overrides`，不匹配 `overridesX/x`。
pub fn strip_prefix<'a>(name: &'a str, prefix: &str) -> Option<&'a str> {
    let prefix = prefix.trim_matches('/');
    if prefix.is_empty() {
        return None;
    }
    let rest = name.strip_prefix(prefix)?;
    let rest = rest.strip_prefix('/')?;
    if rest.is_empty() {
        None
    } else {
        Some(rest)
    }
}

/// 实例目录名：`包名-版本`，短横线分隔（`AGENTS P4` + HANDOFF 默认建议）。
pub fn instance_dir_name(name: &str, version: &str) -> String {
    let name = name.trim();
    let version = version.trim();
    // 用户已经在名字里带了版本就不再追加，避免 `Sample-Pack-v1-v1`。
    let already_has_version =
        !version.is_empty() && name.to_lowercase().ends_with(&format!("-{}", version.to_lowercase()));
    let mut raw = if version.is_empty() || already_has_version {
        name.to_string()
    } else {
        format!("{name}-{version}")
    };
    // Windows 不允许的字符与空白统一成短横线。
    raw = raw
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_whitespace() => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    while raw.contains("--") {
        raw = raw.replace("--", "-");
    }
    let trimmed = raw.trim_matches(|c| c == '-' || c == '.');
    let mut out = if trimmed.is_empty() {
        "instance".to_string()
    } else {
        trimmed.to_string()
    };
    if out.chars().count() > 80 {
        out = out.chars().take(80).collect::<String>();
        out = out.trim_end_matches('-').to_string();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_backslashes_and_dots() {
        assert_eq!(normalize("mods\\a.jar").unwrap(), "mods/a.jar");
        assert_eq!(normalize("./config//x.toml").unwrap(), "config/x.toml");
    }

    #[test]
    fn rejects_escapes_and_absolute() {
        assert!(normalize("../evil.jar").is_err());
        assert!(normalize("mods/../../evil.jar").is_err());
        assert!(normalize("/etc/passwd").is_err());
        assert!(normalize("C:/Windows/x.dll").is_err());
        assert!(normalize("mods/a.jar:stream").is_err());
    }

    #[test]
    fn rejects_reserved_names() {
        assert!(normalize("config/CON.toml").is_err());
        assert!(normalize("config/con.toml").is_err());
        assert!(normalize("config/console.toml").is_ok());
    }

    #[test]
    fn prefix_is_segment_aware() {
        assert_eq!(strip_prefix("overrides/a/b.txt", "overrides"), Some("a/b.txt"));
        assert_eq!(strip_prefix("overrides", "overrides"), None);
        assert_eq!(strip_prefix("overridesX/a.txt", "overrides"), None);
    }

    #[test]
    fn dir_name_uses_hyphen() {
        assert_eq!(instance_dir_name("Better MC", "v60"), "Better-MC-v60");
        assert_eq!(instance_dir_name("Sample-Pack-v1", "v1"), "Sample-Pack-v1");
        assert_eq!(instance_dir_name("  ", ""), "instance");
        assert_eq!(instance_dir_name("a/b:c", "1"), "a-b-c-1");
    }
}

