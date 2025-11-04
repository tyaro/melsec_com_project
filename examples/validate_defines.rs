use std::error::Error;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    println!("validate defines: looking for define/commands.toml and define/device.toml next to exe");
    // commands
    match melsec_mc::command_registry::CommandRegistry::from_exe_define() {
        Ok(_) => {
            // we loaded; validate path
            let exe = std::env::current_exe()?;
            let dir = exe.parent().unwrap();
            let p = dir.join("define").join("commands.toml");
            match melsec_mc::command_registry::CommandRegistry::validate_str(&std::fs::read_to_string(&p)?) {
                Ok(()) => println!("commands.toml: OK ({})", p.display()),
                Err(e) => println!("commands.toml: ERROR: {}", e),
            }
        }
        Err(e) => println!("commands.toml: not found or parse error: {}", e),
    }

    // device
    match melsec_mc::device::find_define_device_toml() {
        Some(p) => {
            match melsec_mc::DeviceRegistry::from_path(&p) {
                Ok(_) => println!("device.toml: OK ({})", p.display()),
                Err(e) => println!("device.toml: ERROR: {}", e),
            }
        }
        None => println!("device.toml: not found next to exe"),
    }

    Ok(())
}
