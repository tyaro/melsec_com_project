pub mod device;
pub mod endpoint;
pub mod error;
pub mod error_codes;
pub mod mc4e;
pub mod parser;
pub mod poller;
pub mod request;
pub mod response;
pub mod store;
pub mod sled_cache;
pub mod transport;
pub mod udp_client;
pub mod transport_adapter;
pub mod command_registry;
pub mod device_registry;

pub use endpoint::ConnectionTarget;
pub use error::MelsecError;
// high-level thin wrappers removed: prefer direct use of `MelsecClient` methods
pub use request::McRequest;
// Backwards-compat deprecated aliases re-exported at crate root for doctests and consumers.
#[allow(deprecated)]
pub use request::Mc3eRequest;
#[allow(deprecated)]
pub use request::Mc3eRequestBuilder;
pub use response::McResponse;
pub use transport::MelsecClient;
pub use udp_client::MelsecUdpClient;
pub use device_registry::DeviceRegistry;
