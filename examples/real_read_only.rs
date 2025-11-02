use std::env;
use std::time::Duration;

use melsec_mc::{MelsecClient, ConnectionTarget};

#[tokio::main]
async fn main() {
    // Usage: cargo run --example real_read_only -- <addr:port>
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
    let timeout = Duration::from_secs(5);
    match MelsecClient::connect_with_timeout(&addr, timeout).await {
        Ok(mut client) => {
            println!("Connected. Running read-only sweep.");
            let target = ConnectionTarget::direct(addr.clone());
            client.set_target(target);

            // Read bits M10 counts 1..6
            for count in 1..=6 {
                println!("Reading {} bit(s) from M10...", count);
                match client.read_bits_for("M", 10, count).await {
                    Ok(bits) => println!("M10 + {} points => {:?}", count, bits),
                    Err(e) => eprintln!("Read bits error (count {}): {:?}", count, e),
                }
                // short pause
                tokio::time::sleep(Duration::from_millis(200)).await;
            }

            // Read words D100 counts 1..4
            for count in 1..=4 {
                println!("Reading {} word(s) from D100...", count);
                match client.read_words_for("D", 100, count).await {
                    Ok(words) => println!("D100 + {} words => {:?}", count, words),
                    Err(e) => eprintln!("Read words error (count {}): {:?}", count, e),
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }

            println!("Read-only sweep complete.");
        }
        Err(e) => {
            eprintln!("Failed to connect: {:?}", e);
            std::process::exit(1);
        }
    }
}
