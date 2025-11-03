use std::env;
use std::process;

// Simple example to manage sled device-code DB.
// Usage from workspace root:
//   cargo run --example manage_sled -- <db_path> list
//   cargo run --example manage_sled -- <db_path> put <key> <value>
//   cargo run --example manage_sled -- <db_path> remove <key>
// Example:
//   cargo run --example manage_sled -- ./sled_db list

// Simple example to manage sled device-code DB.
// Usage:
//   cargo run --example manage_sled -- <db_path> list
//   cargo run --example manage_sled -- <db_path> put D 0xA8
//   cargo run --example manage_sled -- <db_path> remove D

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<String> = env::args().collect();
    // shift off program name
    args.remove(0);

    // If no args provided, run a small demo in ./sled_demo_db
    if args.len() < 2 {
        let db_path = "./sled_demo_db".to_string();
        println!("No args provided — running demo using '{}'", db_path);
        melsec_mc::sled_cache::open_sled_db(&db_path)?;
        // sample puts
        println!("Putting sample entries: D=0xA8, X=10");
        melsec_mc::sled_cache::sled_put("D", "0xA8")?;
        melsec_mc::sled_cache::sled_put("X", "10")?;
        // list
        let entries = melsec_mc::sled_cache::sled_list()?;
        println!("Current DB contents:");
        for (k,v) in entries { println!("  {} = {}", k, v); }
        // remove X
        println!("Removing key X");
        melsec_mc::sled_cache::sled_remove("X")?;
        let entries = melsec_mc::sled_cache::sled_list()?;
        println!("After removal:");
        for (k,v) in entries { println!("  {} = {}", k, v); }
        return Ok(());
    }

    let db_path = args.remove(0);
    let cmd = args.remove(0);

    // Try to open sled DB
    match melsec_mc::sled_cache::open_sled_db(&db_path) {
        Ok(()) => {}
        Err(e) => {
            eprintln!("failed to open sled db: {}", e);
            process::exit(1);
        }
    }

    match cmd.as_str() {
        "list" => {
            let entries = melsec_mc::sled_cache::sled_list()?;
            for (k,v) in entries { println!("{} = {}", k, v); }
        }
        "put" => {
            if args.len() < 2 {
                eprintln!("put requires key and value");
                process::exit(2);
            }
            let key = args.remove(0);
            let val = args.remove(0);
            melsec_mc::sled_cache::sled_put(&key, &val)?;
            println!("OK");
        }
        "remove" => {
            if args.is_empty() {
                eprintln!("remove requires key");
                process::exit(2);
            }
            let key = args.remove(0);
            melsec_mc::sled_cache::sled_remove(&key)?;
            println!("OK");
        }
        _ => {
            eprintln!("unknown command");
            process::exit(2);
        }
    }

    Ok(())
}
