//! MC3E 終了コード（エラーコード）一覧とカテゴリ判定ユーティリティ
//!
//! このファイルは公式マニュアルの抜粋に基づき終了コードを簡潔に表現し、
//! コードの説明とカテゴリ別の判定ヘルパーを提供します。表現は要約された日本語説明です。

/// 定数名は `MC3E_ERR_xxxx` 形式で16進コードを表します。
/// 例: `MC3E_ERR_0000` は 0x0000 (正常完了)

// --- 代表的な終了コード（抜粋） ---
pub const MC3E_ERR_0000: u16 = 0x0000; // 正常完了
pub const MC3E_ERR_0002: u16 = 0x0002; // 読出し/書込み対象範囲の指定に誤りがある

pub const MC3E_ERR_0050: u16 = 0x0050; // サブヘッダ/コマンド/レスポンス種別などの不整合、データ長異常
pub const MC3E_ERR_0051: u16 = 0x0051; // ランダムアクセスで先頭アドレスが範囲外
pub const MC3E_ERR_0052: u16 = 0x0052; // ランダムアクセスで指定ワード数/テキスト長が規定外
pub const MC3E_ERR_0054: u16 = 0x0054; // Ethernet設定のデータ形式(ASCII/BINARY)不整合
pub const MC3E_ERR_0055: u16 = 0x0055; // 実行モード(RUN/STOP)に起因する書込み制限
pub const MC3E_ERR_0056: u16 = 0x0056; // 相手機器からのデバイス指定に誤りがある
pub const MC3E_ERR_0057: u16 = 0x0057; // 点数指定/データ長/コマンド長が規定外
pub const MC3E_ERR_0058: u16 = 0x0058; // 先頭アドレスやファイル/ブロック指定が範囲外
pub const MC3E_ERR_0059: u16 = 0x0059; // 拡張ファイルレジスタ等の指定不正
pub const MC3E_ERR_005B: u16 = 0x005B; // CPU/ユニット間の処理不能等
pub const MC3E_ERR_0060: u16 = 0x0060; // CPU監視タイマを超える通信遅延
pub const MC3E_ERR_0063: u16 = 0x0063; // リモートパスワードのロック等によるアクセス拒否

// バッファメモリ格納エラー領域（マニュアル参照）
pub const MC3E_ERR_BUF_MIN: u16 = 0x00A0;
pub const MC3E_ERR_BUF_MAX: u16 = 0xFFFF;

// ネットワーク / 初期化 / UDP/TCP 周りのエラー(代表)
pub const MC3E_ERR_C001: u16 = 0xC001; // ルータ/IP設定等に誤りがある
pub const MC3E_ERR_C00F: u16 = 0xC00F; // IPアドレスの重複が検出された
pub const MC3E_ERR_C017: u16 = 0xC017; // TCPコネクションのオープンに失敗した
pub const MC3E_ERR_C032: u16 = 0xC032; // TCP/UDPのタイムアウト/ACK未受信等
pub const MC3E_ERR_C033: u16 = 0xC033; // 指定IPの相手機器が存在しない
pub const MC3E_ERR_C034: u16 = 0xC034; // ARPテーブルに相手機器が存在しない

// ICMP / 受信エラー群
pub const MC3E_ERR_C044: u16 = 0xC044;
pub const MC3E_ERR_C048: u16 = 0xC048;

/// 終了コードのカテゴリ（簡易分類）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// カテゴリ判定: 終了コードから簡易カテゴリを返す
pub fn code_category(code: u16) -> ErrorCategory {
    match code {
        0x0000 => ErrorCategory::Success,
        0x0001..=0x00FF => {
            // Protocol / addressing / data-related (map some known codes)
            match code {
                0x0002 => ErrorCategory::Addressing,
                0x0050..=0x005F => ErrorCategory::DataFormat,
                0x0060..=0x006F => ErrorCategory::ExecutionMode,
                0x00A0..=0x00FF => ErrorCategory::BufferRange,
                _ => ErrorCategory::Unknown,
            }
        }
        0x0100..=0xBFFF => ErrorCategory::Unknown,
        0xC000..=0xC0FF => {
            // Network and transport related
            match code {
                0xC044..=0xC048 => ErrorCategory::Icmp,
                0xC030..=0xC03F => ErrorCategory::Transport,
                0xC040..=0xC04F => ErrorCategory::Transport,
                _ => ErrorCategory::Network,
            }
        }
        _ => ErrorCategory::Unknown,
    }
}

/// 簡易判定ヘルパー
pub fn is_network_error(code: u16) -> bool {
    matches!(code, 0xC000..=0xC0FF)
}

pub fn is_buffer_error(code: u16) -> bool {
    (MC3E_ERR_BUF_MIN..=MC3E_ERR_BUF_MAX).contains(&code)
}

pub fn is_transport_error(code: u16) -> bool {
    matches!(code, 0xC030..=0xC04F)
}

pub fn is_icmp_error(code: u16) -> bool {
    matches!(code, 0xC044..=0xC048)
}

/// 終了コードに対する短い説明を返す（翻訳・要約済み）
pub fn code_description(code: u16) -> Option<&'static str> {
    match code {
        MC3E_ERR_0000 => Some("正常完了"),
        MC3E_ERR_0002 => Some("読出し/書込み対象範囲の指定に誤りがある"),
        MC3E_ERR_0050 => Some("コマンド/レスポンス種別やデータ長などの不整合"),
        MC3E_ERR_0051 => Some("ランダムアクセスで先頭アドレスが範囲外"),
        MC3E_ERR_0052 => Some("ランダムアクセスで指定ワード数/テキスト長が規定外"),
        MC3E_ERR_0054 => Some("Ethernet設定のデータ形式(ASCII/BINARY)不整合"),
        MC3E_ERR_0055 => Some("実行モード(RUN/STOP)に起因する書込み制限エラー"),
        MC3E_ERR_0056 => Some("相手機器からのデバイス指定に誤りがある"),
        MC3E_ERR_0057 => Some("点数/データ長/コマンド長が規定外"),
        MC3E_ERR_0058 => Some("先頭アドレスやファイル/ブロック指定が範囲外"),
        MC3E_ERR_0059 => Some("拡張ファイルレジスタ等の指定が不正"),
        MC3E_ERR_005B => Some("相手機器/ユニット間での処理不能/指定値エラー"),
        MC3E_ERR_0060 => Some("CPU監視タイマを超える通信遅延"),
        MC3E_ERR_0063 => Some("リモートパスワードのロック等、アクセス権限による拒否"),
        MC3E_ERR_C001 => Some("ルータ/IPアドレス等の初期ネットワーク設定に誤りがある"),
        MC3E_ERR_C00F => Some("IPアドレスの重複が検出された"),
        MC3E_ERR_C017 => Some("TCPコネクションのオープンに失敗した"),
        MC3E_ERR_C032 => Some("TCP/UDPのタイムアウトやACK未受信等"),
        MC3E_ERR_C033 => Some("指定IPアドレスの相手機器が存在しない"),
        MC3E_ERR_C034 => Some("ARPテーブルに相手機器が存在しない"),
        MC3E_ERR_C044 => Some("ICMPのエラーパケットを受信した"),
        MC3E_ERR_C048 => Some("ICMPのエラーパケットを受信した(別詳細)"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_codes() {
        assert_eq!(code_description(MC3E_ERR_0000), Some("正常完了"));
        assert!(code_description(MC3E_ERR_0054).unwrap().contains("Ethernet"));
        assert_eq!(code_description(MC3E_ERR_C00F), Some("IPアドレスの重複が検出された"));
    }

    #[test]
    fn categories_and_helpers() {
        assert_eq!(code_category(MC3E_ERR_0000), ErrorCategory::Success);
        assert_eq!(code_category(MC3E_ERR_0002), ErrorCategory::Addressing);
        assert!(is_network_error(MC3E_ERR_C017));
        assert!(is_transport_error(MC3E_ERR_C032));
        assert!(is_icmp_error(MC3E_ERR_C044));
        assert!(is_buffer_error(0x00A1));
    }

    #[test]
    fn unknown_code() {
        assert_eq!(code_description(0x9999), None);
    }
}
