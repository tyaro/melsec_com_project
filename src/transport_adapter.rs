use crate::error::MelsecError;

/// Zero-cost enum adapter that unifies TCP and UDP clients without dynamic dispatch.
/// This replaces the previous async-trait based `TransportClient` trait.
pub enum Transport {
    Tcp(crate::transport::MelsecClient),
    Udp(crate::udp_client::MelsecUdpClient),
}

impl Transport {
    pub async fn read_words_for(
        &mut self,
        device: &str,
        address: u32,
        count: u16,
    ) -> Result<Vec<u16>, MelsecError> {
        match self {
            Transport::Tcp(c) => c.read_words_for(device, address, count).await,
            Transport::Udp(u) => u.read_words_for(device, address, count).await,
        }
    }

    pub async fn read_bits_for(
        &mut self,
        device: &str,
        address: u32,
        count: u16,
    ) -> Result<Vec<bool>, MelsecError> {
        match self {
            Transport::Tcp(c) => c.read_bits_for(device, address, count).await,
            Transport::Udp(u) => u.read_bits_for(device, address, count).await,
        }
    }

    pub async fn write_words_for(
        &mut self,
        device: &str,
        address: u32,
        values: &[u16],
    ) -> Result<(), MelsecError> {
        match self {
            Transport::Tcp(c) => c.write_words_for(device, address, values).await,
            Transport::Udp(u) => u.write_words_for(device, address, values).await,
        }
    }

    pub async fn write_bits_for(
        &mut self,
        device: &str,
        address: u32,
        values: &[bool],
    ) -> Result<(), MelsecError> {
        match self {
            Transport::Tcp(c) => c.write_bits_for(device, address, values).await,
            Transport::Udp(u) => u.write_bits_for(device, address, values).await,
        }
    }
}
