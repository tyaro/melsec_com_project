use std::time::Duration;
use crate::{MelsecClient, MelsecError, ConnectionTarget};

/// High-level convenience APIs that open a connection, execute a single
/// operation, and close the connection. These are useful for quick scripts
/// or CLI-style usage where you don't need to reuse a `MelsecClient`.

/// Read words (u16) from `addr` ("host:port").
pub async fn read_words(addr: &str, device: &str, address: u32, count: u16, timeout_secs: Option<u64>) -> Result<Vec<u16>, MelsecError> {
    let to = ConnectionTarget::direct(addr.to_string());
    let timeout = Duration::from_secs(timeout_secs.unwrap_or(5));
    let mut client = MelsecClient::connect_with_target(&to, timeout).await?;
    client.read_words_for(device, address, count).await
}

/// Read bits (bool) from `addr` ("host:port").
pub async fn read_bits(addr: &str, device: &str, address: u32, count: u16, timeout_secs: Option<u64>) -> Result<Vec<bool>, MelsecError> {
    let to = ConnectionTarget::direct(addr.to_string());
    let timeout = Duration::from_secs(timeout_secs.unwrap_or(5));
    let mut client = MelsecClient::connect_with_target(&to, timeout).await?;
    client.read_bits_for(device, address, count).await
}

/// Write words (u16) to `addr` ("host:port").
pub async fn write_words(addr: &str, device: &str, address: u32, values: &[u16], timeout_secs: Option<u64>) -> Result<(), MelsecError> {
    let to = ConnectionTarget::direct(addr.to_string());
    let timeout = Duration::from_secs(timeout_secs.unwrap_or(5));
    let mut client = MelsecClient::connect_with_target(&to, timeout).await?;
    client.write_words_for(device, address, values).await
}

/// Write bits (bool) to `addr` ("host:port").
pub async fn write_bits(addr: &str, device: &str, address: u32, values: &[bool], timeout_secs: Option<u64>) -> Result<(), MelsecError> {
    let to = ConnectionTarget::direct(addr.to_string());
    let timeout = Duration::from_secs(timeout_secs.unwrap_or(5));
    let mut client = MelsecClient::connect_with_target(&to, timeout).await?;
    client.write_bits_for(device, address, values).await
}

// Variants that operate on an existing, connected `MelsecClient` without
// creating a new TCP connection. These are useful when the caller already
// holds a client and wants convenience wrappers that accept device/address.
pub async fn read_words_with_client(client: &mut MelsecClient, device: &str, address: u32, count: u16) -> Result<Vec<u16>, MelsecError> {
    client.read_words_for(device, address, count).await
}

pub async fn read_bits_with_client(client: &mut MelsecClient, device: &str, address: u32, count: u16) -> Result<Vec<bool>, MelsecError> {
    client.read_bits_for(device, address, count).await
}

pub async fn write_words_with_client(client: &mut MelsecClient, device: &str, address: u32, values: &[u16]) -> Result<(), MelsecError> {
    client.write_words_for(device, address, values).await
}

pub async fn write_bits_with_client(client: &mut MelsecClient, device: &str, address: u32, values: &[bool]) -> Result<(), MelsecError> {
    client.write_bits_for(device, address, values).await
}
