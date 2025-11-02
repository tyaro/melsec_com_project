// Thin shim: re-export the transport-level MelsecClient. The heavy implementation
// has been moved to `transport.rs` and other functionality split into modules.
pub use crate::transport::MelsecClient;
