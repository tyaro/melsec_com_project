//! 高レベルの便宜的ヘルパー。
//!
//! 本モジュールは主に 2 種類のヘルパーを提供します:
//! - ワンショット型: 指定したアドレスに接続して単一操作を実行し接続を閉じる（簡易スクリプト向け）。
//! - クライアント利用型: 既存の `&mut MelsecClient` を受け取り、再接続せずに複数の操作を行う（長時間運用や連続操作向け）。
//!
//! # Examples
//!
//! ワンショット（接続→読み取り→切断）例:
//!
//! ```no_run
//! use melsec_mc::read_bits;
//! #[tokio::main]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     // PLC のアドレスとデバイス指定の例
//!     let addr = "192.168.1.40:4020";
//!     let device = "M"; // ビットデバイスの例
//!     // M10 から 4 点読み取る（タイムアウト 5 秒）
//!     let bits = read_bits(addr, device, 10, 4, Some(5)).await?;
//!     println!("read bits: {:?}", bits);
//!     Ok(())
//! }
//! ```
//!
//! クライアント再利用（接続を作って複数操作）例:
//!
//! ```no_run
//! use melsec_mc::{MelsecClient, ConnectionTarget};
//! use melsec_mc::high_level::read_words_with_client;
//! #[tokio::main]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let target = ConnectionTarget::direct("192.168.1.40:4020".to_string());
//!     // タイムアウト 5 秒で接続
//!     let mut client = MelsecClient::connect_with_target(&target, std::time::Duration::from_secs(5)).await?;
//!     // D100 から 2 ワード読み取り
//!     let words = read_words_with_client(&mut client, "D", 100, 2).await?;
//!     println!("read words: {:?}", words);
//!     Ok(())
//! }
//! ```

//! 書き込みのワンショット例（doc-test、コンパイルはされるが実行はされない `no_run`）:
//!
//! ```no_run
//! use melsec_mc::high_level;
//! #[tokio::main]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let addr = "192.168.1.40:4020";
//!
//!     // ワード書き込みの例: D100 に 2 ワードを書き込む
//!     let words = vec![0x1122u16, 0x3344u16];
//!     high_level::write_words(addr, "D", 100, &words, Some(5)).await?;
//!
//!     // ビット書き込みの例: M10 から 4 点を設定
//!     let bits = vec![true, false, true, true];
//!     high_level::write_bits(addr, "M", 10, &bits, Some(5)).await?;
//!
//!     Ok(())
//! }
//! ```

use std::time::Duration;
use crate::{MelsecClient, MelsecError, ConnectionTarget};


/// 指定ホスト（`addr` = "host:port"）からワード（u16）を読み取ります。
///
/// この関数は短命の接続を張って読み取りを行い、結果のワード配列を返します（ワンショット型）。
pub async fn read_words(addr: &str, device: &str, address: u32, count: u16, timeout_secs: Option<u64>) -> Result<Vec<u16>, MelsecError> {
    let to = ConnectionTarget::direct(addr.to_string());
    let timeout = Duration::from_secs(timeout_secs.unwrap_or(5));
    let mut client = MelsecClient::connect_with_target(&to, timeout).await?;
    client.read_words_for(device, address, count).await
}

/// 指定ホスト（`addr` = "host:port"）からビット（bool）を読み取ります。
///
/// 短命の接続を開いてビット読み取りを行い、結果の bool ベクタを返します（ワンショット型）。
pub async fn read_bits(addr: &str, device: &str, address: u32, count: u16, timeout_secs: Option<u64>) -> Result<Vec<bool>, MelsecError> {
    let to = ConnectionTarget::direct(addr.to_string());
    let timeout = Duration::from_secs(timeout_secs.unwrap_or(5));
    let mut client = MelsecClient::connect_with_target(&to, timeout).await?;
    client.read_bits_for(device, address, count).await
}

/// 指定ホスト（`addr` = "host:port"）へワード（u16）を書き込みます。
///
/// 短命の接続を開いて指定されたワード列を書き込みます（ワンショット型）。
pub async fn write_words(addr: &str, device: &str, address: u32, values: &[u16], timeout_secs: Option<u64>) -> Result<(), MelsecError> {
    let to = ConnectionTarget::direct(addr.to_string());
    let timeout = Duration::from_secs(timeout_secs.unwrap_or(5));
    let mut client = MelsecClient::connect_with_target(&to, timeout).await?;
    client.write_words_for(device, address, values).await
}

/// 指定ホスト（`addr` = "host:port"）へビット（bool）を書き込みます。
///
/// 短命の接続を開いて指定されたビット列を書き込みます（ワンショット型）。
pub async fn write_bits(addr: &str, device: &str, address: u32, values: &[bool], timeout_secs: Option<u64>) -> Result<(), MelsecError> {
    let to = ConnectionTarget::direct(addr.to_string());
    let timeout = Duration::from_secs(timeout_secs.unwrap_or(5));
    let mut client = MelsecClient::connect_with_target(&to, timeout).await?;
    client.write_bits_for(device, address, values).await
}

// ---------------------------------------------------------------------------
// Helpers that operate on an existing `MelsecClient`
// ---------------------------------------------------------------------------

/// 既存の `MelsecClient` を使ってワードを読み取ります（再接続なし）。
///
/// `MelsecClient::read_words_for` の薄いラッパーです。既に接続済みのクライアントに対して使います。
pub async fn read_words_with_client(client: &mut MelsecClient, device: &str, address: u32, count: u16) -> Result<Vec<u16>, MelsecError> {
    client.read_words_for(device, address, count).await
}

/// 既存の `MelsecClient` を使ってビットを読み取ります（再接続なし）。
pub async fn read_bits_with_client(client: &mut MelsecClient, device: &str, address: u32, count: u16) -> Result<Vec<bool>, MelsecError> {
    client.read_bits_for(device, address, count).await
}

/// 既存の `MelsecClient` を使ってワードを書き込みます（再接続なし）。
pub async fn write_words_with_client(client: &mut MelsecClient, device: &str, address: u32, values: &[u16]) -> Result<(), MelsecError> {
    client.write_words_for(device, address, values).await
}

/// 既存の `MelsecClient` を使ってビットを書き込みます（再接続なし）。
pub async fn write_bits_with_client(client: &mut MelsecClient, device: &str, address: u32, values: &[bool]) -> Result<(), MelsecError> {
    client.write_bits_for(device, address, values).await
}
