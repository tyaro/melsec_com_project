// 高レベルの便宜的ヘルパー
//
// 本モジュールは次の 2 種類のヘルパーを提供します:
// - ワンショット型: 指定したアドレスに接続して単一操作を実行し接続を閉じる。簡易スクリプト向け。
// - クライアント利用型: 既存の `&mut MelsecClient` を受け取り、再接続せずに複数の操作を行う。長時間運用や連続操作向け。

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
