use std::time::Duration;
use crate::{MelsecClient, MelsecError, ConnectionTarget};

//! High-level convenience helpers
//!
//! This module exposes two flavors of helpers:
//! - one-shot helpers that open a TCP connection, perform a single operation and close it;
//! - helpers that accept an existing `&mut MelsecClient` so callers that reuse a client
//!   across multiple operations don't need to reconnect each time.

/// Read words (u16) from `addr` ("host:port").
///
/// This helper opens a short-lived connection to `addr`, performs the read and
/// returns the resulting vector of words.
pub async fn read_words(addr: &str, device: &str, address: u32, count: u16, timeout_secs: Option<u64>) -> Result<Vec<u16>, MelsecError> {
    let to = ConnectionTarget::direct(addr.to_string());
    let timeout = Duration::from_secs(timeout_secs.unwrap_or(5));
    let mut client = MelsecClient::connect_with_target(&to, timeout).await?;
    client.read_words_for(device, address, count).await
}

/// Read bits (bool) from `addr` ("host:port").
///
/// Opens a short-lived connection, performs the bit read and returns the bool vector.
pub async fn read_bits(addr: &str, device: &str, address: u32, count: u16, timeout_secs: Option<u64>) -> Result<Vec<bool>, MelsecError> {
    let to = ConnectionTarget::direct(addr.to_string());
    let timeout = Duration::from_secs(timeout_secs.unwrap_or(5));
    let mut client = MelsecClient::connect_with_target(&to, timeout).await?;
    client.read_bits_for(device, address, count).await
}

/// Write words (u16) to `addr` ("host:port").
///
/// Opens a short-lived connection and writes the provided words.
pub async fn write_words(addr: &str, device: &str, address: u32, values: &[u16], timeout_secs: Option<u64>) -> Result<(), MelsecError> {
    let to = ConnectionTarget::direct(addr.to_string());
    let timeout = Duration::from_secs(timeout_secs.unwrap_or(5));
    let mut client = MelsecClient::connect_with_target(&to, timeout).await?;
    client.write_words_for(device, address, values).await
}

/// Write bits (bool) to `addr` ("host:port").
///
/// Opens a short-lived connection and writes the provided bits.
pub async fn write_bits(addr: &str, device: &str, address: u32, values: &[bool], timeout_secs: Option<u64>) -> Result<(), MelsecError> {
    let to = ConnectionTarget::direct(addr.to_string());
    let timeout = Duration::from_secs(timeout_secs.unwrap_or(5));
    let mut client = MelsecClient::connect_with_target(&to, timeout).await?;
    client.write_bits_for(device, address, values).await
}

// ---------------------------------------------------------------------------
// Helpers that operate on an existing `MelsecClient`
// ---------------------------------------------------------------------------

/// Read words using an existing `MelsecClient` (no reconnect).
///
/// This is a thin wrapper around `MelsecClient::read_words_for` for convenience.
pub async fn read_words_with_client(client: &mut MelsecClient, device: &str, address: u32, count: u16) -> Result<Vec<u16>, MelsecError> {
    client.read_words_for(device, address, count).await
}

/// Read bits using an existing `MelsecClient` (no reconnect).
pub async fn read_bits_with_client(client: &mut MelsecClient, device: &str, address: u32, count: u16) -> Result<Vec<bool>, MelsecError> {
    client.read_bits_for(device, address, count).await
}

/// Write words using an existing `MelsecClient` (no reconnect).
pub async fn write_words_with_client(client: &mut MelsecClient, device: &str, address: u32, values: &[u16]) -> Result<(), MelsecError> {
    client.write_words_for(device, address, values).await
}

/// Write bits using an existing `MelsecClient` (no reconnect).
pub async fn write_bits_with_client(client: &mut MelsecClient, device: &str, address: u32, values: &[bool]) -> Result<(), MelsecError> {
    client.write_bits_for(device, address, values).await
}
