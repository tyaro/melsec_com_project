use serde_json::Value as JsonValue;

use crate::plc_series::PLCSeries;
use crate::config::config as global_config;
use crate::mc_define::Protocol;
use crate::endpoint::ConnectionTarget;
use crate::request::McRequest;
use crate::response::McResponse;
use crate::error::MelsecError;
use crate::commands::Command;
use crate::command_registry::{CommandRegistry, GLOBAL_COMMAND_REGISTRY, create_read_words_params, create_read_bits_params, create_write_words_params, create_write_bits_params};

use std::time::Duration;
use tokio::time::sleep;

fn maybe_log_payload(label: &str, payload: &[u8]) {
    if global_config().log_mc_payloads {
        let hex = payload.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ");
        log::debug!("[MC PAYLOAD {}] {}", label, hex);
    }
}

const DEFAULT_MONITORING_TIMER: u16 = 5; // 0 means "no monitoring"
const DEFAULT_CLIENT_NAME: &str = "client";

/// Represents a connection target (PLC endpoint) including address, access route and monitor timer.
 pub struct McClient {
     pub target: ConnectionTarget,
     pub plc_series: PLCSeries,
     pub protocol: Protocol,
     pub monitoring_timer: u16,
     pub client_name: String,
 }
 impl McClient {
    /// Create a new `McClient` with full options.
    #[must_use]
    pub fn new() -> Self {
        // On first client creation, attempt to set embedded definitions as global defaults.
        // Ignore errors (registry may already be set by the application or tests).
        let _ = CommandRegistry::load_and_set_global_from_src();
        let _ = crate::error_codes::register_error_codes_from_src();
         Self {
             target: ConnectionTarget::new(),
             plc_series: PLCSeries::R,
             protocol: Protocol::Tcp,
             monitoring_timer: DEFAULT_MONITORING_TIMER,
             client_name: DEFAULT_CLIENT_NAME.to_string(),
         }
     }
     #[must_use]
     pub fn with_target(mut self, target: ConnectionTarget) -> Self {
         self.target = target;
         self
     }
    #[must_use]
    pub const fn with_plc_series(mut self, series: PLCSeries) -> Self {
         self.plc_series = series;
         self
     }
     #[must_use]
    pub const fn with_protocol(mut self, protocol: Protocol) -> Self {
         self.protocol = protocol;
         self
     }
     #[must_use]
    pub const fn with_monitoring_timer(mut self, timer: u16) -> Self {
         self.monitoring_timer = timer;
         self
     }
     #[must_use]
     pub fn with_client_name(mut self, name: impl Into<String>) -> Self {
         self.client_name = name.into();
         self
     }

    // Common helper to check MC response end-code and convert to MelsecError when non-zero.
    // This is an associated function because it does not need `self`.
    fn check_response_end_code(response: &McResponse) -> Result<(), MelsecError> {
        if response.has_end_code {
            if let Some(code) = response.end_code {
                if code != 0 {
                    let name = crate::error_codes::code_name(code).unwrap_or_default();
                    let desc = crate::error_codes::code_description(code).unwrap_or_default();
                    let mut extra = String::new();
                    if !name.is_empty() && !desc.is_empty() {
                        extra = format!(" ({name}: {desc})");
                    } else if !name.is_empty() {
                        extra = format!(" ({name})");
                    } else if !desc.is_empty() {
                        extra = format!(" ({desc})");
                    }
                    return Err(MelsecError::Protocol(format!("device end code: 0x{code:04X}{extra}")));
                }
            }
        }
        Ok(())
    }

    // read_words コマンドを実行して応答伝文から生データを取得する
    pub async fn read_words(&self, device: &str, count: u16) -> Result<JsonValue, MelsecError> {
        let params = create_read_words_params(device, count);

        // コマンド仕様を取得してリクエスト伝文を構築
        let reg = GLOBAL_COMMAND_REGISTRY.get().ok_or_else(|| MelsecError::Protocol("global registry not set".into()))?;
        let spec = reg.get(Command::ReadWords).ok_or_else(|| MelsecError::Protocol("command not found".into()))?;

        let request_data = spec.build_request(&params, Some(self.plc_series))?;

        // McRequest構築
        let mc_req = McRequest::new()
            .with_access_route(self.target.access_route)
            .try_with_request_data(request_data)?;
        let mc_payload = mc_req.build();

        maybe_log_payload("read_words", &mc_payload);

        // Send/receive using selected transport (TCP/UDP)
        let timeout = if self.monitoring_timer > 0 { Some(Duration::from_secs(u64::from(self.monitoring_timer))) } else { None };
    let buf = self.send_and_recv_with_retry(&mc_payload, timeout).await?;
                // parse response
                let response: McResponse = McResponse::try_new(&buf)?;
                // centralized end-code check
                Self::check_response_end_code(&response)?;

        let response_data = spec.parse_response(&params, &response.data)?;
        Ok(response_data)
    }

    pub async fn read_bits(&self, device: &str, count: u16) -> Result<JsonValue, MelsecError> {
        let params = create_read_bits_params(device, count);
        let reg = GLOBAL_COMMAND_REGISTRY.get().ok_or_else(|| MelsecError::Protocol("global registry not set".into()))?;
        let spec = reg.get(Command::ReadBits).ok_or_else(|| MelsecError::Protocol("command not found".into()))?;

        let request_data = spec.build_request(&params, Some(self.plc_series))?;
        let mc_req = McRequest::new()
            .with_access_route(self.target.access_route)
            .try_with_request_data(request_data)?;
        let mc_payload = mc_req.build();

        maybe_log_payload("read_bits", &mc_payload);

    let timeout = if self.monitoring_timer > 0 { Some(Duration::from_secs(u64::from(self.monitoring_timer))) } else { None };
    let buf = self.send_and_recv_with_retry(&mc_payload, timeout).await?;
        let response: McResponse = McResponse::try_new(&buf)?;
    Self::check_response_end_code(&response)?;
        let response_data = spec.parse_response(&params, &response.data)?;
        Ok(response_data)
    }

    pub async fn write_words(&self, device: &str, values: &[u16]) -> Result<JsonValue, MelsecError> {
        let request_params = create_write_words_params(device, values);
        let reg = GLOBAL_COMMAND_REGISTRY.get().ok_or_else(|| MelsecError::Protocol("global registry not set".into()))?;
        let spec = reg.get(Command::WriteWords).ok_or_else(|| MelsecError::Protocol("command not found".into()))?;

        let request_data = spec.build_request(&request_params, Some(self.plc_series))?;
        let mc_req = McRequest::new()
            .with_access_route(self.target.access_route)
            .try_with_request_data(request_data)?;
        let mc_payload = mc_req.build();

        maybe_log_payload("write_words", &mc_payload);

    let timeout = if self.monitoring_timer > 0 { Some(Duration::from_secs(u64::from(self.monitoring_timer))) } else { None };
    let buf = self.send_and_recv_with_retry(&mc_payload, timeout).await?;
        let response: McResponse = McResponse::try_new(&buf)?;
    Self::check_response_end_code(&response)?;
        let response_data = spec.parse_response(&request_params, &response.data)?;
        Ok(response_data)
    }

    pub async fn write_bits(&self, device: &str, values: &[bool]) -> Result<JsonValue, MelsecError> {
        let request_params = create_write_bits_params(device, values);
        let reg = GLOBAL_COMMAND_REGISTRY.get().ok_or_else(|| MelsecError::Protocol("global registry not set".into()))?;
        let spec = reg.get(Command::WriteBits).ok_or_else(|| MelsecError::Protocol("command not found".into()))?;

        let request_data = spec.build_request(&request_params, Some(self.plc_series))?;
        let mc_req = McRequest::new()
            .with_access_route(self.target.access_route)
            .try_with_request_data(request_data)?;
        let mc_payload = mc_req.build();

        maybe_log_payload("write_bits", &mc_payload);

    let timeout = if self.monitoring_timer > 0 { Some(Duration::from_secs(u64::from(self.monitoring_timer))) } else { None };
    let buf = self.send_and_recv_with_retry(&mc_payload, timeout).await?;
        let response: McResponse = McResponse::try_new(&buf)?;
    Self::check_response_end_code(&response)?;
        let response_data = spec.parse_response(&request_params, &response.data)?;
        Ok(response_data)
    }

    // write_nibbles was removed: use `write_bits` (booleans) or
    // `create_write_4bit_params_high_first` + low-level build_request/send if you need
    // to craft raw 4-bit payloads. The high-level `write_bits` API handles boolean
    // points and packs them into 4-bit nibbles as required by common PLC variants.

    /// Send payload using configured protocol with automatic retries and exponential backoff for TCP.
    async fn send_and_recv_with_retry(&self, mc_payload: &[u8], timeout: Option<Duration>) -> Result<Vec<u8>, MelsecError> {
        // Configurable parameters via env vars
        // MELSEC_TCP_RETRY_ATTEMPTS (default 3)
        // MELSEC_TCP_RETRY_BACKOFF_MS (base backoff in ms, default 100)
    let attempts: usize = global_config().melsec_tcp_retry_attempts;
    let base_backoff_ms: u64 = global_config().melsec_tcp_retry_backoff_ms;

    let mut last_err: Option<MelsecError> = None;
        for attempt in 1..=attempts {
            let res = match self.protocol {
                Protocol::Tcp => crate::transport::send_and_recv_tcp(&self.target.addr, mc_payload, timeout).await,
                Protocol::Udp => crate::transport::send_and_recv_udp(&self.target.addr, mc_payload, timeout).await,
            };
            match res {
                Ok(buf) => return Ok(buf),
                Err(e) => {
                    last_err = Some(e);
                    // log retryable error when debug enabled
                    let dump = global_config().melsec_dump_on_error;
                    if dump {
                        if let Some(ref err) = last_err {
                            log::warn!("[MC RETRY] attempt {}/{} failed for {} proto={:?}, error={}", attempt, attempts, self.target.addr, self.protocol, err);
                        }
                    }
                    // if last attempt, break and return error
                    if attempt == attempts { break; }
                    // exponential backoff
                    // cap the exponent to avoid unbounded shifts and avoid usize->u32 truncation
                    let exp = u32::try_from(attempt.saturating_sub(1).min(63)).unwrap_or(63);
                    let backoff = base_backoff_ms.saturating_mul(2u64.pow(exp));
                    sleep(Duration::from_millis(backoff)).await;
                }
            }
        }
        Err(last_err.unwrap_or_else(|| MelsecError::Protocol("unknown transport error".into())))
    }

}   
impl Default for McClient {
    fn default() -> Self {
        Self::new()
    } 
}





