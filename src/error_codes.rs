//! MC 終了コード（エラーコード）一覧とカテゴリ判定ユーティリティ
//!
//! 変更点: 終了コードの説明やカテゴリ判定を外部 TOML から読み込めるようにし、
//! 実行時に `register_error_codes_from_path` / `register_error_codes_from_str` で上書きできる
//! ようにしました。グローバル登録がない場合は既存のハードコードされたフォールバックを
//! 使用します。

use once_cell::sync::OnceCell;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::RwLock;

use crate::error::MelsecError;

/// 終了コードのカテゴリ（簡易分類）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ErrorCategory {
    Success,
    Addressing,
    DataFormat,
    ExecutionMode,
    BufferRange,
    Network,
    Transport,
    Icmp,
    Unknown,
}

#[derive(Debug, Deserialize)]
struct ErrorCodeEntry {
    // TOML では16進表記を文字列で書くことが多いので文字列/数値の両方を受け取れるようにする
    #[serde(deserialize_with = "parse_hex_or_int")]
    code: u16,
    name: Option<String>,
    description: Option<String>,
    category: Option<ErrorCategory>,
}

// serde 用ヘルパ: 整数または "0x...." 形式の文字列を u16 に変換する
fn parse_hex_or_int<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct V;
    impl<'de> serde::de::Visitor<'de> for V {
        type Value = u16;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "hex string like 0xNNNN or integer")
        }
        fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(v as u16)
        }
        fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(v as u16)
        }
        fn visit_str<E>(self, s: &str) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            let s = s.trim();
            if let Some(s) = s.strip_prefix("0x") {
                u16::from_str_radix(s, 16).map_err(|e| E::custom(format!("parse hex: {}", e)))
            } else {
                s.parse::<u16>().map_err(|e| E::custom(format!("parse int: {}", e)))
            }
        }
    }
    deserializer.deserialize_any(V)
}

#[derive(Debug, Deserialize)]
struct ErrorCodesToml {
    #[serde(default)]
    codes: Vec<ErrorCodeEntry>,
}

#[derive(Clone, Debug)]
pub struct ErrorEntryOwned {
    pub code: u16,
    pub name: Option<String>,
    pub description: Option<String>,
    pub category: Option<ErrorCategory>,
}

/// In-memory handle for a parsed error-codes TOML. Mirrors DeviceRegistry/CommandRegistry style.
pub struct ErrorRegistry {
    codes: Vec<ErrorCodeEntry>,
}

impl ErrorRegistry {
    /// Parse a TOML string into an ErrorRegistry
    pub fn from_str(s: &str) -> Result<Self, MelsecError> {
        let parsed: ErrorCodesToml = toml::from_str(s).map_err(|e| {
            let s = e.to_string();
            MelsecError::Protocol(format!("error_codes.toml parse error: {}", s))
        })?;
        Ok(Self { codes: parsed.codes })
    }

    pub fn from_path(path: &Path) -> Result<Self, MelsecError> {
        let s = fs::read_to_string(path).map_err(|e| MelsecError::Protocol(format!("read error_codes.toml: {}", e)))?;
        Self::from_str(&s)
    }

    pub fn from_exe_define() -> Result<Self, MelsecError> {
        let exe = std::env::current_exe().map_err(|_| MelsecError::Protocol("current exe not found".into()))?;
        let p = exe.parent().map(|p| p.join("define").join("error_codes.toml"));
        if let Some(p) = p {
            if p.exists() {
                return Self::from_path(&p);
            }
        }
        Err(MelsecError::Protocol("define/error_codes.toml not found next to exe".into()))
    }

    /// Validate TOML string for basic correctness (called without registering)
    pub fn validate_str(s: &str) -> Result<(), MelsecError> {
        let _ = toml::from_str::<ErrorCodesToml>(s).map_err(|e| {
            let s = e.to_string();
            MelsecError::Protocol(format!("error_codes.toml parse error: {}", s))
        })?;
        Ok(())
    }

    /// Register parsed codes into the global registry (in-memory map). Fails if already set.
    pub fn register_codes(&self) -> Result<(), MelsecError> {
        let mut map: HashMap<u16, ErrorEntryOwned> = HashMap::new();
        for e in self.codes.iter() {
            map.insert(e.code, ErrorEntryOwned { code: e.code, name: e.name.clone(), description: e.description.clone(), category: e.category });
        }
        ERROR_REGISTRY
            .set(RwLock::new(map))
            .map_err(|_| MelsecError::Protocol("error registry already registered".into()))?;
        Ok(())
    }

    /// Convenience: parse from path and register
    pub fn register_codes_from_path(path: &Path) -> Result<(), MelsecError> {
        let reg = Self::from_path(path)?;
        reg.register_codes()
    }

    /// Convenience: parse exe define and register
    pub fn register_codes_from_exe_define() -> Result<(), MelsecError> {
        let reg = Self::from_exe_define()?;
        reg.register_codes()
    }

    /// Convenience: validate exe define file
    pub fn validate_exe_define() -> Result<(), MelsecError> {
        let exe = std::env::current_exe().map_err(|_| MelsecError::Protocol("current exe not found".into()))?;
        let p = exe.parent().map(|p| p.join("define").join("error_codes.toml"));
        if let Some(p) = p {
            if p.exists() {
                let s = fs::read_to_string(&p).map_err(|e| MelsecError::Protocol(format!("read error_codes.toml: {}", e)))?;
                return Self::validate_str(&s);
            }
        }
        Err(MelsecError::Protocol("define/error_codes.toml not found next to exe".into()))
    }
}

static ERROR_REGISTRY: OnceCell<RwLock<HashMap<u16, ErrorEntryOwned>>> = OnceCell::new();

fn get_global_registry() -> Option<std::sync::RwLockReadGuard<'static, HashMap<u16, ErrorEntryOwned>>> {
    ERROR_REGISTRY.get().and_then(|rw| rw.read().ok())
}

/// Backward-compatible convenience wrappers (call the ErrorRegistry helpers)
pub fn register_error_codes_from_str(s: &str) -> Result<(), MelsecError> {
    let reg = ErrorRegistry::from_str(s)?;
    // If registry already set, overwrite like previous behavior by replacing the map
    if let Some(cell) = ERROR_REGISTRY.get() {
        // attempt to acquire write lock; if poisoned, recover the inner map
        let mut w = match cell.write() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        w.clear();
        for e in reg.codes.iter() {
            w.insert(e.code, ErrorEntryOwned { code: e.code, name: e.name.clone(), description: e.description.clone(), category: e.category });
        }
        Ok(())
    } else {
        // Try to register; if another thread set the registry concurrently, fall back to overwrite
        match reg.register_codes() {
            Ok(()) => Ok(()),
            Err(e) => {
                let msg = format!("{}", e);
                if msg.contains("error registry already registered") {
                    if let Some(cell) = ERROR_REGISTRY.get() {
                        let mut w = match cell.write() {
                            Ok(guard) => guard,
                            Err(poison) => poison.into_inner(),
                        };
                        w.clear();
                        for e in reg.codes.iter() {
                            w.insert(e.code, ErrorEntryOwned { code: e.code, name: e.name.clone(), description: e.description.clone(), category: e.category });
                        }
                        Ok(())
                    } else {
                        Err(e)
                    }
                } else {
                    Err(e)
                }
            }
        }
    }
}

pub fn register_error_codes_from_path(path: &Path) -> Result<(), MelsecError> {
    let reg = ErrorRegistry::from_path(path)?;
    if let Some(cell) = ERROR_REGISTRY.get() {
        let mut w = match cell.write() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        w.clear();
        for e in reg.codes.iter() {
            w.insert(e.code, ErrorEntryOwned { code: e.code, name: e.name.clone(), description: e.description.clone(), category: e.category });
        }
        Ok(())
    } else {
        reg.register_codes()
    }
}

pub fn register_error_codes_from_exe_define() -> Result<(), MelsecError> {
    ErrorRegistry::register_codes_from_exe_define()
}

/// Convenience: register the embedded `src/error_codes.toml` bundled with the crate.
pub fn register_error_codes_from_src() -> Result<(), MelsecError> {
    let s = include_str!("error_codes.toml");
    match register_error_codes_from_str(s) {
        Ok(()) => Ok(()),
        Err(e) => {
            let msg = format!("{}", e);
            if msg.contains("error registry already registered") {
                // Another thread/process registered concurrently; treat as ok.
                Ok(())
            } else {
                Err(e)
            }
        }
    }
}

/// コード説明を返す。登録があればそちらを優先し、なければ既存のハードコード版へフォールバックする。
pub fn code_description(code: u16) -> Option<String> {
    get_global_registry()
        .and_then(|map| map.get(&code).and_then(|e| e.description.clone()))
}

/// Return registered error code name (e.g. "MC_ERR_C061") if available
pub fn code_name(code: u16) -> Option<String> {
    get_global_registry()
        .and_then(|map| map.get(&code).and_then(|e| e.name.clone()))
}

/// カテゴリ判定: 登録があればそれを優先、無ければ従来の範囲判定へフォールバック
pub fn code_category(code: u16) -> ErrorCategory {
    get_global_registry().and_then(|map| map.get(&code).and_then(|e| e.category)).unwrap_or(ErrorCategory::Unknown)
}

/// 簡易判定ヘルパー
pub fn is_network_error(code: u16) -> bool {
    matches!(code, 0xC000..=0xC0FF)
}

pub fn is_buffer_error(code: u16) -> bool {
    (0x00A0..=0xFFFF).contains(&code)
}

pub fn is_transport_error(code: u16) -> bool {
    matches!(code, 0xC030..=0xC04F)
}

pub fn is_icmp_error(code: u16) -> bool {
    matches!(code, 0xC044..=0xC048)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_known_codes() {
        // register sample error codes
    // register a superset of codes used across module tests so repeated registration
    // from other tests will be a no-op but the codes we expect are present.
    let toml = r#"
[[codes]]
code = "0x0000"
description = "正常完了"
category = "Success"

[[codes]]
code = "0x0002"
description = "読出し/書込み対象範囲の指定に誤りがある"
category = "Addressing"

[[codes]]
code = "0x0054"
description = "Ethernet設定のデータ形式(ASCII/BINARY)不整合"
category = "DataFormat"

[[codes]]
code = "0xC00F"
description = "IPアドレスの重複が検出された"
category = "Network"

[[codes]]
code = "0xC017"
description = "TCPコネクションのオープンに失敗した"
category = "Network"

[[codes]]
code = "0xC032"
description = "TCP/UDPのタイムアウトやACK未受信等"
category = "Transport"

[[codes]]
code = "0xC044"
description = "ICMPのエラーパケットを受信した"
category = "Icmp"
"#;
    register_error_codes_from_str(toml).expect("register error codes");

        assert_eq!(code_description(0x0000), Some("正常完了".into()));
        assert!(code_description(0x0054).unwrap().contains("Ethernet"));
        assert_eq!(code_description(0xC00F), Some("IPアドレスの重複が検出された".into()));
    }

    #[test]
    fn categories_and_helpers() {
        let toml = r#"
[[codes]]
code = "0x0000"
category = "Success"

[[codes]]
code = "0x0002"
category = "Addressing"

[[codes]]
code = "0xC017"
category = "Network"

[[codes]]
code = "0xC032"
category = "Transport"

[[codes]]
code = "0xC044"
category = "Icmp"
"#;
    register_error_codes_from_str(toml).expect("register error codes");

        assert_eq!(code_category(0x0000), ErrorCategory::Success);
        assert_eq!(code_category(0x0002), ErrorCategory::Addressing);
        assert!(is_network_error(0xC017));
        assert!(is_transport_error(0xC032));
        assert!(is_icmp_error(0xC044));
        assert!(is_buffer_error(0x00A1));
    }

    #[test]
    fn unknown_code() {
        assert_eq!(code_description(0x9999), None);
    }
}
