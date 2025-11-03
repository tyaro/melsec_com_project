//! MC4E プロトコル定義モジュール（mc3e からリネーム）
//!
//! このモジュールは MC4E / MC3E フレームの定数と簡易ユーティリティを提供します。主に
//! MC4E 形式（応答にシリアルを含む拡張形式）を想定した名前で公開します。
//! - サブヘッダ（要求/応答）の定義
//! - ヘッダサイズ、アクセス経路のデフォルト値
//! - コマンド／サブコマンド定数
//! - 簡易な end-code 名前解決
//!
//! NOTE: 低レイヤーのフレーム構築やパーサは別モジュールで実装されています。

/// 汎用 MC ヘッダサイズ（MC3E のヘッダ長を指します）
pub const MC_HEADER_SIZE: usize = 11;

/// 汎用 MC 要求サブヘッダ（デフォルトは MC3E 系列: 0x50 0x00）
pub const MC_SUBHEADER_REQUEST: [u8; 2] = [0x50, 0x00];

/// 汎用 MC 応答サブヘッダ（デフォルトは MC3E 系列: 0xD0 0x00）
pub const MC_SUBHEADER_RESPONSE: [u8; 2] = [0xD0, 0x00];

// 互換性: 既存の `MC3E_` 名を deprecated エイリアスとして残す。
// しばらくの間は両方が存在します。将来的に `MC3E_` 名は削除予定です。
#[deprecated(note = "Use MC_HEADER_SIZE instead (MC3E_ names are deprecated)")]
pub const MC3E_HEADER_SIZE: usize = MC_HEADER_SIZE;

#[deprecated(note = "Use MC_SUBHEADER_REQUEST instead (MC3E_ names are deprecated)")]
pub const MC3E_SUBHEADER_REQUEST: [u8; 2] = MC_SUBHEADER_REQUEST;

#[deprecated(note = "Use MC_SUBHEADER_RESPONSE instead (MC3E_ names are deprecated)")]
pub const MC3E_SUBHEADER_RESPONSE: [u8; 2] = MC_SUBHEADER_RESPONSE;

/// MC4E ヘッダサイズ（シリアル番号付きフレームを含む）
pub const MC4E_HEADER_SIZE: usize = 15;

/// MC4E 要求サブヘッダ
pub const MC4E_SUBHEADER_REQUEST: [u8; 2] = [0x54, 0x00];

/// MC4E 応答サブヘッダ
pub const MC4E_SUBHEADER_RESPONSE: [u8; 2] = [0xD4, 0x00];

/// アクセス経路（デフォルト）: ネットワーク0x00、PC番号0xFF、IO番号0x03FF、局番号0x00
pub const MC_ACCESS_PATH_DEFAULT: [u8; 5] = [0x00, 0xFF, 0xFF, 0x03, 0x00];

/// MC コマンド定義（プロトコル上は 2 バイトフィールド、wire はリトルエンディアン）
pub const MC_CMD_READ_WORD: u16 = 0x0104;
pub const MC_CMD_WRITE_WORD: u16 = 0x0114;
pub const MC_CMD_READ_BIT: u16 = 0x0104;
pub const MC_CMD_WRITE_BIT: u16 = 0x0114;

/// MC サブコマンド（Q/R 系列）
pub const MC_SUBCMD_Q_WORD: u16 = 0x0000;
pub const MC_SUBCMD_Q_BIT: u16 = 0x0100;
pub const MC_SUBCMD_R_WORD: u16 = 0x0200;
pub const MC_SUBCMD_R_BIT: u16 = 0x0300;

// MC end-code 定義（共通）
// Placeholder / canonical end-code constants. Add or replace with full table later.
pub const MC_END_OK: u16 = 0x0000;
pub const MC_END_ERROR_GENERAL: u16 = 0x0001;
pub const MC_END_ERROR_ILLEGAL_DATA: u16 = 0x0002;
pub const MC_END_ERROR_DEVICE_NOT_FOUND: u16 = 0x0003;

/// Return a short static name for a known end-code, or None if unknown.
pub fn end_code_name(code: u16) -> Option<&'static str> {
    match code {
        MC_END_OK => Some("OK"),
        MC_END_ERROR_GENERAL => Some("GENERAL_ERROR"),
        MC_END_ERROR_ILLEGAL_DATA => Some("ILLEGAL_DATA"),
        MC_END_ERROR_DEVICE_NOT_FOUND => Some("DEVICE_NOT_FOUND"),
        _ => None,
    }
}

// 再エクスポート: 詳細なエラーコード表を別ファイルで提供
// `src/error_codes.rs` に定義した説明付きコードを公開します。
pub use crate::error_codes::*;
