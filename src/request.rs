use crate::mc_define::MC_SUBHEADER_REQUEST;
use crate::mc_define::AccessRoute;
use std::sync::atomic::{AtomicU16, Ordering};

// Global serial counter for MC4E requests. Starts at 1 and increments per-request.
static SERIAL_COUNTER: AtomicU16 = AtomicU16::new(1);

fn next_serial() -> u16 {
    // Atomically increment, wrapping from 0xFFFF back to 1.
    match SERIAL_COUNTER.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |v| {
        if v == 0xFFFF { Some(1) } else { Some(v.wrapping_add(1)) }
    }) {
        Ok(prev) => if prev == 0xFFFF { 1 } else { prev.wrapping_add(1) },
        Err(curr) => curr, // fallback to current value
    }
}

// McRequest
pub struct McRequest {
    pub subheader: [u8; 2],
    pub access_route: AccessRoute,
    pub request_data_len: u16,
    pub monitoring_timer: u16,
    pub request_data: Vec<u8>,
    pub serial_number: u16,
}

impl McRequest {
  // builder pattern で McRequest を構築するためのメソッド群を追加
  pub fn new() -> Self {
      McRequest {
          subheader: MC_SUBHEADER_REQUEST,
          access_route: AccessRoute::default(),
          request_data_len: 0,
          monitoring_timer: 0x1000,
          request_data: Vec::new(),
          // assign an incremented serial number for each new request
          serial_number: next_serial(),
      }
  }
  pub fn with_subheader(mut self, subheader: [u8; 2]) -> Self {
      self.subheader = subheader;
      self
  }
  pub fn with_access_route(mut self, access_route: AccessRoute) -> Self {
      self.access_route = access_route;
      self
  }
  pub fn with_request_data(mut self, request_data: Vec<u8>) -> Self {
      self.request_data_len = (request_data.len() + 2) as u16;
      self.request_data = request_data;
      self
  }
  pub fn with_serial_number(mut self, serial_number: u16) -> Self {
      self.serial_number = serial_number;
      self
  }
  pub fn with_monitoring_timer(mut self, monitoring_timer: u16) -> Self {
      self.monitoring_timer = monitoring_timer;
      self
  }
  pub fn build(self) -> Vec<u8> {
      Self::build_mc_payload(&self)
  }

  fn build_mc_payload(request: &McRequest) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&request.subheader);
    payload.extend_from_slice(&request.serial_number.to_le_bytes());
    payload.extend(0x0000u16.to_le_bytes());
    payload.extend_from_slice(&request.access_route.to_bytes());
    payload.extend_from_slice(&request.request_data_len.to_le_bytes());
    payload.extend_from_slice(&request.monitoring_timer.to_be_bytes());
    payload.extend_from_slice(&request.request_data);
    payload
  }

    // シリアルナンバーは  
}

