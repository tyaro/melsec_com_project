fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ") }

fn unpack_4bit_payload(bytes: &[u8], count: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(count);
    let mut i = 0usize;
    for b in bytes.iter() {
        if i >= count { break; }
        let low = b & 0x0F;
        out.push(low);
        i += 1;
        if i >= count { break; }
        let high = (b >> 4) & 0x0F;
        out.push(high);
        i += 1;
    }
    out
}

fn main() {
    // raw bytes observed from PLC
    let resp_bytes: Vec<u8> = vec![0x10u8, 0x10u8, 0x10u8, 0x10u8, 0x10u8, 0x10u8];
    println!("RECV raw bytes: {}", hex(&resp_bytes));

    // archived example: decode_m20_resp.rs
    // This example has been archived to keep the examples/ directory minimal.
    // See examples/simple.rs for a minimal usage example.

}
