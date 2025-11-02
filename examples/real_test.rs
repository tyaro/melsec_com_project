use std::env;
use std::time::Duration;

use melsec_mc::{MelsecClient, ConnectionTarget};

#[tokio::main]
async fn main() {
    // Usage: cargo run --example real_test -- <addr:port>
    // Or set env MC_TARGET to addr:port
    let args: Vec<String> = env::args().collect();
    let addr = if args.len() > 1 {
        args[1].clone()
    } else if let Ok(v) = env::var("MC_TARGET") {
        v
    } else {
        eprintln!("Usage: provide target as first arg or set MC_TARGET env var (e.g. 192.168.1.10:5000)");
        std::process::exit(2);
    };

    println!("Connecting to {}...", addr);
    // short timeout for example
    let timeout = Duration::from_secs(5);
    match MelsecClient::connect_with_timeout(&addr, timeout).await {
        Ok(mut client) => {
            println!("Connected.");
            // set a direct connection target
            let target = ConnectionTarget::direct(addr.clone());
            client.set_target(target);

            // 1) Read 3 bits starting at M10
            println!("Reading 3 bits from M10...");
            match client.read_bits_for("M", 10, 3).await {
                Ok(bits) => println!("Read bits: {:?}", bits),
                Err(e) => eprintln!("Read bits error: {:?}", e),
            }

            // 2) Write 3 bits to M10 (true, false, true)
            println!("Writing bits [true,false,true] to M10...");
            let values = vec![true, false, true];
            match client.write_bits_for("M", 10, &values).await {
                Ok(()) => println!("Write bits succeeded."),
                Err(e) => eprintln!("Write bits error: {:?}", e),
            }

            // 3) Read 2 words from D100
            println!("Reading 2 words from D100...");
            match client.read_words_for("D", 100, 2).await {
                Ok(words) => println!("Read words: {:?}", words),
                Err(e) => eprintln!("Read words error: {:?}", e),
            }

            // 4) Write 2 words to D100
            println!("Writing words [0x1122, 0x3344] to D100...");
            match client.write_words_for("D", 100, &[0x1122u16, 0x3344u16]).await {
                Ok(()) => println!("Write words succeeded."),
                Err(e) => eprintln!("Write words error: {:?}", e),
            }

            // Done
            println!("Example run complete.");
        }
        Err(e) => {
            eprintln!("Failed to connect: {:?}", e);
            std::process::exit(1);
        }
    }
}
