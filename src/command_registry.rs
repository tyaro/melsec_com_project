use serde::Deserialize;
use serde_json::Value as JsonValue;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::error::MelsecError;
use crate::commands::Command;
use crate::plc_series::PLCSeries;
use crate::device::{device_by_code, DeviceType};

#[derive(Debug, Deserialize)]
struct CommandFile {
    #[serde(rename = "command")]
    pub commands: Vec<CommandSpecRaw>,
}

// Command enum is defined centrally in `src/commands.rs` and imported above.

#[derive(Debug, Deserialize)]
pub struct CommandSpecRaw {
    pub id: Command,
    // name may be provided as a table with localized strings
    pub name: Option<NameField>,
    pub command_code: u16,
    /// subcommand may be a single integer or a table like { Q = 0x0000, R = 0x0200 }
    pub subcommand: Option<toml::Value>,
    pub device_family: Option<String>,
    /// optional per-command limits for total points across blocks
    pub limits: Option<toml::Value>,
    pub min_count: Option<u32>,
    pub max_count: Option<u32>,
    pub request_format: Vec<String>,
    pub response_format: Vec<String>,
    pub block_templates: Option<Vec<BlockTemplateRaw>>,
    pub examples: Option<HashMap<String, String>>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct NameField {
    pub jp: Option<String>,
    pub en: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BlockTemplateRaw {
    pub name: String,
    pub repeat_field: String,
    pub fields: Vec<String>,
    /// optional per-block device category override: Bit/Word/DoubleWord/Any
    pub device_family: Option<String>,
}

#[derive(Debug, Clone)]
pub enum FieldKind {
    FixedBytes { n: usize, le: bool },
    Words { le: bool },
    Rest,
}

#[derive(Debug, Clone)]
pub struct FieldSpec {
    pub name: String,
    pub kind: FieldKind,
}

#[derive(Debug)]
pub struct BlockTemplate {
    pub name: String,
    pub repeat_field: String,
    pub fields: Vec<FieldSpec>,
    pub device_family: Option<DeviceFamily>,
}

#[derive(Debug)]
pub struct CommandSpec {
    pub id: Command,
    pub name: Option<NameField>,
    pub command_code: u16,
    pub subcommand: Option<SubcommandSpec>,
    pub device_family: DeviceFamily,
    pub request_fields: Vec<FieldSpec>,
    pub response_format: Vec<String>,
    pub response_entries: Vec<ResponseEntry>,
    pub block_templates: Vec<BlockTemplate>,
    pub limits: Option<Limits>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceFamily {
    Any,
    Bit,
    Word,
    DoubleWord,
}

#[derive(Debug, Clone)]
pub struct Limits {
    pub word_points: Option<u64>,
    pub dword_points: Option<u64>,
    pub bit_points: Option<u64>,
}

#[derive(Debug, Clone)]
pub enum SubcommandSpec {
    Single(u16),
    PerSeries(std::collections::HashMap<String, u16>),
}

#[derive(Debug, Clone)]
pub enum ResponseEntry {
    BlockWords { name: String, le: bool },
    BlockBitsPacked { name: String, lsb_first: bool },
    /// Nibble blocks: each point is represented as 4 bits (0..15).
    /// high_first=true means the high nibble (bits 7..4) is the first point in the byte.
    BlockNibbles { name: String, high_first: bool },
}

pub struct CommandRegistry {
    by_id: HashMap<Command, CommandSpec>,
}

use once_cell::sync::OnceCell;

pub static GLOBAL_COMMAND_REGISTRY: OnceCell<CommandRegistry> = OnceCell::new();

impl CommandRegistry {
    /// Install this registry as the global (process-wide) registry. Can only be set once.
    pub fn set_global(self) -> Result<(), MelsecError> {
        GLOBAL_COMMAND_REGISTRY
            .set(self)
            .map_err(|_| MelsecError::Protocol("global CommandRegistry already set".into()))
    }

    /// Return a reference to the global registry if one has been registered.
    pub fn global() -> Option<&'static CommandRegistry> {
        GLOBAL_COMMAND_REGISTRY.get()
    }

    /// Convenience: load `define/commands.toml` next to exe and set as global.
    pub fn load_and_set_global_from_exe_define() -> Result<(), MelsecError> {
        let reg = Self::from_exe_define()?;
        reg.set_global()
    }

    /// Convenience: load `src/commands.toml` compiled into the crate and set as global.
    /// This mirrors `device.rs` behavior of embedding canonical data at compile time.
    pub fn load_and_set_global_from_src() -> Result<(), MelsecError> {
        let s = include_str!("./commands.toml");
        let reg = Self::from_str(s)?;
        reg.set_global()
    }
}

impl CommandRegistry {
    pub fn from_path(path: &Path) -> Result<Self, MelsecError> {
        let s = fs::read_to_string(path).map_err(|e| MelsecError::Protocol(format!("read toml: {}", e)))?;
        Self::from_str(&s)
    }

    /// Load `commands.toml` from a `define` directory placed next to the running executable.
    /// e.g. if the executable is `.../bin/app.exe`, this will look for `.../bin/define/commands.toml`.
    pub fn from_exe_define() -> Result<Self, MelsecError> {
        let exe = std::env::current_exe().map_err(|e| MelsecError::Protocol(format!("current_exe: {}", e)))?;
        let dir = exe.parent().ok_or_else(|| MelsecError::Protocol("cannot determine executable directory".to_string()))?;
        let define_path = dir.join("define").join("commands.toml");
        if !define_path.exists() {
            return Err(MelsecError::Protocol(format!("commands.toml not found at {}", define_path.display())));
        }
        Self::from_path(&define_path)
    }

    pub fn from_str(toml_str: &str) -> Result<Self, MelsecError> {
        let cf: CommandFile = toml::from_str(toml_str).map_err(|e| {
            let s = e.to_string();
            if let Some((line, col)) = extract_line_col_from_msg(&s) {
                MelsecError::Protocol(format!("toml parse error at {}:{}: {}", line, col, s))
            } else {
                MelsecError::Protocol(format!("toml parse error: {}", s))
            }
        })?;
        let mut by_id = HashMap::new();
        for raw in cf.commands.into_iter() {
            let req_fields = raw
                .request_format
                .iter()
                .map(|s| parse_field_spec(s))
                .collect::<Result<Vec<_>, _>>()?;
            let mut bts = Vec::new();
            if let Some(bt_raws) = raw.block_templates {
                for btr in bt_raws.into_iter() {
                    let fields = btr
                        .fields
                        .iter()
                        .map(|s| parse_field_spec(s))
                        .collect::<Result<Vec<_>, _>>()?;
                    // parse optional block-level device_family
                    let bf = match btr.device_family.as_ref().map(|s| s.as_str()) {
                        Some("Bit") | Some("bit") => Some(DeviceFamily::Bit),
                        Some("Word") | Some("word") => Some(DeviceFamily::Word),
                        Some("DoubleWord") | Some("doubleword") => Some(DeviceFamily::DoubleWord),
                        Some(_) => Some(DeviceFamily::Any),
                        None => None,
                    };
                    bts.push(BlockTemplate {
                        name: btr.name,
                        repeat_field: btr.repeat_field,
                        fields,
                        device_family: bf,
                    });
                }
            }
            // parse response_format entries into structured ResponseEntry values
            let mut resp_entries: Vec<ResponseEntry> = Vec::new();
            for rf in raw.response_format.iter() {
                // expected forms: "word_blocks:blocks_words_le" or "bit_blocks:blocks_bits_packed[:lsb|:msb]"
                let parts: Vec<&str> = rf.split(':').collect();
                if parts.len() < 2 {
                    return Err(MelsecError::Protocol(format!("invalid response_format: {}", rf)));
                }
                let name = parts[0].to_string();
                let kind = parts[1];
                match kind {
                    "blocks_words_le" => resp_entries.push(ResponseEntry::BlockWords { name, le: true }),
                    "blocks_words_be" => resp_entries.push(ResponseEntry::BlockWords { name, le: false }),
                    "blocks_bits_packed" => {
                        // optional param for lsb/msb
                        let mut lsb = true;
                        if parts.len() >= 3 {
                            let p = parts[2];
                            if p == "msb" { lsb = false; }
                        }
                        resp_entries.push(ResponseEntry::BlockBitsPacked { name, lsb_first: lsb });
                    }
                    "blocks_nibbles" => {
                        // optional param for high/low nibble order
                        let mut high_first = true;
                        if parts.len() >= 3 {
                            let p = parts[2];
                            if p == "low" { high_first = false; }
                        }
                        resp_entries.push(ResponseEntry::BlockNibbles { name, high_first });
                    }
                    other => return Err(MelsecError::Protocol(format!("unsupported response kind: {}", other))),
                }
            }

            // Normalize subcommand: could be integer or table { Q = 0x..., R = 0x... }
            let sub_spec = match raw.subcommand {
                Some(toml::Value::Integer(i)) => Some(SubcommandSpec::Single(i as u16)),
                Some(toml::Value::Table(tbl)) => {
                    let mut map: std::collections::HashMap<String, u16> = std::collections::HashMap::new();
                    for (k, v) in tbl.into_iter() {
                        if let toml::Value::Integer(iv) = v {
                            map.insert(k, iv as u16);
                        }
                    }
                    Some(SubcommandSpec::PerSeries(map))
                }
                Some(_) => return Err(MelsecError::Protocol("invalid subcommand field type".into())),
                None => None,
            };

            // parse device_family string into enum (default Any)
            let device_family = match raw.device_family.as_ref().map(|s| s.as_str()) {
                Some("Bit") | Some("bit") => DeviceFamily::Bit,
                Some("Word") | Some("word") => DeviceFamily::Word,
                Some("DoubleWord") | Some("doubleword") => DeviceFamily::DoubleWord,
                Some(_) => DeviceFamily::Any,
                None => DeviceFamily::Any,
            };

            // parse optional limits table: { word_points = N, dword_points = N, bit_points = N }
            let limits = match raw.limits {
                Some(ref v) => {
                    // attempt to parse as table
                    if let toml::Value::Table(ref tbl) = v {
                        let wp = tbl.get("word_points").and_then(|x| x.as_integer()).map(|i| i as u64);
                        let dp = tbl.get("dword_points").and_then(|x| x.as_integer()).map(|i| i as u64);
                        let bp = tbl.get("bit_points").and_then(|x| x.as_integer()).map(|i| i as u64);
                        Some(Limits { word_points: wp, dword_points: dp, bit_points: bp })
                    } else {
                        None
                    }
                }
                None => None,
            };

            let spec = CommandSpec {
                id: raw.id.clone(),
                name: raw.name,
                command_code: raw.command_code,
                subcommand: sub_spec,
                device_family,
                request_fields: req_fields,
                response_format: raw.response_format,
                response_entries: resp_entries,
                block_templates: bts,
                limits,
            };
            by_id.insert(raw.id, spec);
        }
        Ok(Self { by_id })
    }

    /// Validate the TOML string for command definitions. Performs structural and semantic checks
    /// (unique ids, field spec parsing, block repeat fields present, response_format names refer
    /// to known blocks/fields).
    pub fn validate_str(toml_str: &str) -> Result<(), MelsecError> {
        let cf: CommandFile = toml::from_str(toml_str).map_err(|e| {
            let s = e.to_string();
            if let Some((line, col)) = extract_line_col_from_msg(&s) {
                MelsecError::Protocol(format!("toml parse error at {}:{}: {}", line, col, s))
            } else {
                MelsecError::Protocol(format!("toml parse error: {}", s))
            }
        })?;
        let mut ids = std::collections::HashSet::new();
        for cmd in cf.commands.iter() {
            if !ids.insert(cmd.id.clone()) {
                return Err(MelsecError::Protocol(format!("duplicate command id: {}", cmd.id.as_str())));
            }
            // validate request_format entries
            let mut req_names = Vec::new();
            for rf in cmd.request_format.iter() {
                let fs = parse_field_spec(rf)?;
                req_names.push(fs.name);
            }
            // validate block templates
            if let Some(bts) = cmd.block_templates.as_ref() {
                for bt in bts.iter() {
                    // repeat_field must exist in req_names
                    if !req_names.iter().any(|n| n == &bt.repeat_field) {
                        return Err(MelsecError::Protocol(format!("block template '{}' repeat_field '{}' not found in request_format for command {}", bt.name, bt.repeat_field, cmd.id.as_str())));
                    }
                    // validate optional device_family string on block template if present
                    if let Some(df) = bt.device_family.as_ref() {
                        match df.as_str() {
                            "Bit" | "bit" | "Word" | "word" | "DoubleWord" | "doubleword" | "Any" | "any" => {}
                            _ => return Err(MelsecError::Protocol(format!("invalid device_family '{}' on block template '{}' for command {}", df, bt.name, cmd.id.as_str()))),
                        }
                    }
                    // validate block field specs
                    for f in bt.fields.iter() {
                        let _ = parse_field_spec(f)?;
                    }
                }
            }
            // validate response_format entries
            for rf in cmd.response_format.iter() {
                let parts: Vec<&str> = rf.split(':').collect();
                if parts.len() < 2 {
                    return Err(MelsecError::Protocol(format!("invalid response_format entry: {}", rf)));
                }
                let name = parts[0];
                // allow response name to be either a request field or a pluralized block name
                let mut ok = req_names.iter().any(|n| n == name);
                if !ok {
                    if let Some(bts) = cmd.block_templates.as_ref() {
                        for bt in bts.iter() {
                            if format!("{}s", bt.name) == name {
                                ok = true;
                                break;
                            }
                        }
                    }
                }
                if !ok {
                    return Err(MelsecError::Protocol(format!("response_format name '{}' not found in request fields or block templates for command {}", name, cmd.id.as_str())));
                }
            }
        }
        Ok(())
    }

    /// Get a command spec by `Command` enum. Prefer this typed API to avoid
    /// repeated string parsing at call sites.
    pub fn get(&self, id: Command) -> Option<&CommandSpec> {
        self.by_id.get(&id)
    }

    /// Convenience: lookup by string id (parses into `Command`).
    pub fn get_by_str(&self, id: &str) -> Option<&CommandSpec> {
        match id.parse::<Command>() {
            Ok(cmd) => self.by_id.get(&cmd),
            Err(_) => None,
        }
    }
}

fn parse_field_spec(s: &str) -> Result<FieldSpec, MelsecError> {
    // format: name:type[:param]
    let parts: Vec<&str> = s.splitn(2, ':').collect();
    if parts.len() != 2 {
        return Err(MelsecError::Protocol(format!("invalid field spec: {}", s)));
    }
    let name = parts[0].to_string();
    let typ = parts[1];
    // handle common patterns
    if typ == "rest" || typ == ".." {
        return Ok(FieldSpec { name, kind: FieldKind::Rest });
    }
    if typ.starts_with("words") {
        let le = typ.ends_with("le");
        return Ok(FieldSpec { name, kind: FieldKind::Words { le } });
    }
    // e.g., 3le, 2be, 1
    if typ.ends_with("le") || typ.ends_with("be") {
        let le = typ.ends_with("le");
        let nstr = typ.trim_end_matches("le").trim_end_matches("be");
        let n: usize = nstr.parse().map_err(|_| MelsecError::Protocol(format!("invalid byte width: {}", typ)))?;
        return Ok(FieldSpec { name, kind: FieldKind::FixedBytes { n, le } });
    }
    // numeric single bytes like "1", "2"
    if let Ok(n) = typ.parse::<usize>() {
        return Ok(FieldSpec { name, kind: FieldKind::FixedBytes { n, le: true } });
    }
    Err(MelsecError::Protocol(format!("unsupported field type: {}", typ)))
}

fn extract_line_col_from_msg(msg: &str) -> Option<(usize, usize)> {
    // Look for patterns like "line N column M" or "at line N column M"
    if let Some(pos) = msg.find("line ") {
        let after = &msg[pos + 5..];
        // parse number
        let mut digits = String::new();
        for ch in after.chars() {
            if ch.is_ascii_digit() { digits.push(ch); } else { break; }
        }
        if !digits.is_empty() {
            if let Ok(line) = digits.parse::<usize>() {
                if let Some(pos2) = after.find("column ") {
                    let after2 = &after[pos2 + 7..];
                    let mut digs2 = String::new();
                    for ch in after2.chars() {
                        if ch.is_ascii_digit() { digs2.push(ch); } else { break; }
                    }
                    if !digs2.is_empty() {
                        if let Ok(col) = digs2.parse::<usize>() {
                            return Some((line, col));
                        }
                    }
                }
            }
        }
    }
    None
}

impl CommandSpec {

    /// Return a display name for this command in the requested language.
    /// `lang` supports "jp" (or "ja") and "en". If the requested language
    /// is not present, falls back to the other one if available.
    pub fn display_name(&self, lang: &str) -> Option<&str> {
        let name = self.name.as_ref()?;
        match lang {
            "jp" | "ja" => {
                if let Some(s) = name.jp.as_ref() { Some(s.as_str()) }
                else { name.en.as_ref().map(|s| s.as_str()) }
            }
            "en" => {
                if let Some(s) = name.en.as_ref() { Some(s.as_str()) }
                else { name.jp.as_ref().map(|s| s.as_str()) }
            }
            _ => {
                // default: prefer english then japanese
                if let Some(s) = name.en.as_ref() { Some(s.as_str()) }
                else { name.jp.as_ref().map(|s| s.as_str()) }
            }
        }
    }

    /// Build request bytes from params. params is a JSON object where arrays or objects
    /// are used for block templates (e.g. "word_blocks": [{...}, ...])
    /// `plc_series` optionally indicates the target PLC series (Q/R) so per-series
    /// subcommand mappings can be resolved. If `None`, a reasonable default is chosen
    /// (prefer Q if present in a per-series map).
    pub fn build_request(&self, params: &JsonValue, plc_series: Option<PLCSeries>) -> Result<Vec<u8>, MelsecError> {
        let mut out: Vec<u8> = Vec::new();

        // Validate device categories early based on either the command's declared device_family
        // or a per-block device_family override when present. If a device_code is present in
        // params (top-level or block entries) and the device type doesn't match the declared
        // family, return an error.
        let validate_code_for_family = |code_num: u64, family: DeviceFamily| -> Result<(), MelsecError> {
            let code = code_num as u8;
            if let Some(dev) = device_by_code(code) {
                match family {
                    DeviceFamily::Any => {}
                    DeviceFamily::Bit => {
                        if dev.category != DeviceType::Bit {
                            return Err(MelsecError::Protocol(format!("command '{}' requires a bit device but device code 0x{:02X} is {:?}", self.id.as_str(), code, dev.category)));
                        }
                    }
                    DeviceFamily::Word => {
                        if !(dev.category == DeviceType::Word || dev.category == DeviceType::DoubleWord) {
                            return Err(MelsecError::Protocol(format!("command '{}' requires a word device but device code 0x{:02X} is {:?}", self.id.as_str(), code, dev.category)));
                        }
                    }
                    DeviceFamily::DoubleWord => {
                        if dev.category != DeviceType::DoubleWord {
                            return Err(MelsecError::Protocol(format!("command '{}' requires a double-word device but device code 0x{:02X} is {:?}", self.id.as_str(), code, dev.category)));
                        }
                    }
                }
            }
            Ok(())
        };

        // top-level device_code check uses command-level family
        if let Some(dc) = params.get("device_code").and_then(|v| v.as_u64()) {
            validate_code_for_family(dc, self.device_family)?;
        }
        // check block entries using block-level family when present otherwise fall back to command-level
        for bt in &self.block_templates {
            let key = format!("{}s", bt.name);
            if let Some(arr) = params.get(&key).and_then(|v| v.as_array()) {
                for entry in arr.iter() {
                    if let Some(obj) = entry.as_object() {
                        if let Some(dc) = obj.get("device_code").and_then(|v| v.as_u64()) {
                            let family = bt.device_family.unwrap_or(self.device_family);
                            validate_code_for_family(dc, family)?;
                        }
                    }
                }
            }
        }

        // helper to get value for a field name
        let get_num = |name: &str| -> Result<u64, MelsecError> {
            // special-case command/subcommand
            if name == "command" {
                return Ok(self.command_code as u64);
            }
            if name == "subcommand" {
                // Resolve subcommand depending on the provided PLC series (if any) or use
                // Single/default value.
                let sub = match &self.subcommand {
                    Some(SubcommandSpec::Single(v)) => Some(*v),
                    Some(SubcommandSpec::PerSeries(map)) => {
                        if let Some(series) = plc_series {
                            let key = match series {
                                PLCSeries::Q => "Q",
                                PLCSeries::R => "R",
                            };
                            if let Some(v) = map.get(key) { Some(*v) }
                            else { map.values().next().copied() }
                        } else {
                            // Prefer Q if caller didn't provide series info, else pick first available
                            if let Some(v) = map.get("Q") { Some(*v) }
                            else { map.values().next().copied() }
                        }
                    }
                    None => None,
                };
                return Ok(sub.unwrap_or(0) as u64);
            }
            // word_block_count/bit_block_count computed from params
            if name == "word_block_count" {
                if let Some(arr) = params.get("word_blocks").and_then(|v| v.as_array()) {
                    return Ok(arr.len() as u64);
                }
                return Ok(0);
            }
            if name == "bit_block_count" {
                if let Some(arr) = params.get("bit_blocks").and_then(|v| v.as_array()) {
                    return Ok(arr.len() as u64);
                }
                return Ok(0);
            }
            if let Some(v) = params.get(name) {
                if v.is_number() {
                    if let Some(i) = v.as_u64() { return Ok(i); }
                    if let Some(f) = v.as_f64() { return Ok(f as u64); }
                }
            }
            Err(MelsecError::Protocol(format!("missing numeric param: {}", name)))
        };

        // write fields sequentially
        for f in &self.request_fields {
            match &f.kind {
                FieldKind::FixedBytes { n, le } => {
                    let v = get_num(&f.name)?;
                    // Special-case endianness/width for certain protocol fields:
                    // - command/subcommand are defined little-endian in commands.toml semantics
                    // - device_code: on Q-series it's 1 byte; on R-series it's 2 bytes (0x00XX) and treated little-endian
                    let (effective_n, effective_le) = if f.name == "command" || f.name == "subcommand" {
                        (*n, true)
                    } else if f.name == "device_code" {
                        match plc_series {
                            Some(PLCSeries::R) => (2usize, true),
                            _ => (1usize, true),
                        }
                    } else if f.name == "start_addr" {
                        // Q-series uses 3 bytes LE for start_addr; R-series uses 4 bytes LE
                        match plc_series {
                            Some(PLCSeries::R) => (4usize, true),
                            _ => ( *n, *le ),
                        }
                    } else {
                        (*n, *le)
                    };
                    write_n_bytes(&mut out, effective_n, v, effective_le);
                }
                FieldKind::Words { le } => {
                    // expects a count field to indicate number of words or data passed separately
                    // here we expect the params to contain either the raw array under f.name or a numeric
                    if let Some(arr) = params.get(&f.name).and_then(|v| v.as_array()) {
                        for item in arr.iter() {
                            if let Some(num) = item.as_u64() {
                                let n = num as u16;
                                if *le {
                                    out.extend_from_slice(&n.to_le_bytes());
                                } else {
                                    out.extend_from_slice(&n.to_be_bytes());
                                }
                            } else {
                                return Err(MelsecError::Protocol(format!("word array item not number: {}", f.name)));
                            }
                        }
                    } else {
                        return Err(MelsecError::Protocol(format!("expected array for words field: {}", f.name)));
                    }
                }
                FieldKind::Rest => {
                    // allow top-level rest fields to append a raw payload provided as an array of numbers
                    if let Some(arr) = params.get(&f.name).and_then(|v| v.as_array()) {
                        for it in arr.iter() {
                            let b = it.as_u64().ok_or(MelsecError::Protocol(format!("payload item not number: {}", f.name)))? as u8;
                            out.push(b);
                        }
                    }
                }
            }
        }

        // Append blocks in the order of block_templates (caller should have ordered them as desired)
        // Before emitting block bytes, validate cumulative counts against optional limits
        if let Some(lim) = &self.limits {
            let mut total_words: u64 = 0;
            let mut total_dwords: u64 = 0;
            let mut total_bits: u64 = 0;
            for bt in &self.block_templates {
                let key = format!("{}s", bt.name);
                if let Some(arr) = params.get(&key).and_then(|v| v.as_array()) {
                    for entry in arr.iter() {
                        if let Some(obj) = entry.as_object() {
                            if let Some(dc) = obj.get("device_code").and_then(|v| v.as_u64()) {
                                if let Some(count) = obj.get("count").and_then(|v| v.as_u64()) {
                                    if let Some(dev) = device_by_code(dc as u8) {
                                        match dev.category {
                                            DeviceType::Word => total_words += count,
                                            DeviceType::DoubleWord => total_dwords += count,
                                            DeviceType::Bit => total_bits += count,
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // compare totals with limits (if provided). For bit limits that are expressed as words
            // (e.g. "960ワード分"), caller sets bit_points to number of bits; we compare directly.
            if let Some(wp) = lim.word_points {
                if total_words > wp {
                    return Err(MelsecError::Protocol(format!("command '{}' exceeds word_points limit: {} > {}", self.id.as_str(), total_words, wp)));
                }
            }
            if let Some(dp) = lim.dword_points {
                if total_dwords > dp {
                    return Err(MelsecError::Protocol(format!("command '{}' exceeds dword_points limit: {} > {}", self.id.as_str(), total_dwords, dp)));
                }
            }
            if let Some(bp) = lim.bit_points {
                if total_bits > bp {
                    return Err(MelsecError::Protocol(format!("command '{}' exceeds bit_points limit: {} > {}", self.id.as_str(), total_bits, bp)));
                }
            }
        }

        for bt in &self.block_templates {
            // params key is plural by convention: e.g. word_block -> word_blocks
            let key = format!("{}s", bt.name);
            let arr = params.get(&key).and_then(|v| v.as_array()).ok_or(
                MelsecError::Protocol(format!("missing block array: {}", key))
            )?;
            for entry in arr.iter() {
                if !entry.is_object() { return Err(MelsecError::Protocol("block entry must be object".into())); }
                let map = entry.as_object().unwrap();
                for fld in &bt.fields {
                    match &fld.kind {
                        FieldKind::FixedBytes { n, le } => {
                            let val = map.get(&fld.name).and_then(|v| v.as_u64()).ok_or(
                                MelsecError::Protocol(format!("missing block field {}", fld.name))
                            )?;
                            // handle device_code width for R-series in block templates as well
                            let (effective_n, effective_le) = if fld.name == "device_code" {
                                match plc_series {
                                    Some(PLCSeries::R) => (2usize, true),
                                    _ => (1usize, true),
                                }
                            } else if fld.name == "start_addr" {
                                match plc_series {
                                    Some(PLCSeries::R) => (4usize, true),
                                    _ => (*n, *le),
                                }
                            } else {
                                (*n, *le)
                            };
                            write_n_bytes(&mut out, effective_n, val, effective_le);
                        }
                        FieldKind::Words { le } => {
                            // treat block-level words as word-array under field name
                            if let Some(warr) = map.get(&fld.name).and_then(|v| v.as_array()) {
                                for it in warr.iter() {
                                    let num = it.as_u64().ok_or(MelsecError::Protocol("word array item not number".into()))?;
                                    let nnum = num as u16;
                                    if *le { out.extend_from_slice(&nnum.to_le_bytes()); } else { out.extend_from_slice(&nnum.to_be_bytes()); }
                                }
                            } else {
                                // maybe a count field: write as 2byte count
                                let num = map.get(&fld.name).and_then(|v| v.as_u64()).ok_or(MelsecError::Protocol(format!("missing field {}", fld.name)))?;
                                let nnum = num as u16;
                                if *le { out.extend_from_slice(&nnum.to_le_bytes()); } else { out.extend_from_slice(&nnum.to_be_bytes()); }
                            }
                        }
                        FieldKind::Rest => {}
                    }
                }
            }
        }

        Ok(out)
    }

    /// Parse response bytes given the same params used when building the request.
    /// Returns a JSON value with keys like "word_blocks" and "bit_blocks" containing arrays.
    pub fn parse_response(&self, params: &JsonValue, bytes: &[u8]) -> Result<JsonValue, MelsecError> {
        let mut offset = 0usize;
        // Prepare a mapping of param arrays for quick lookup (e.g. "word_blocks" -> Vec)
        let mut cached_arrays: HashMap<String, Vec<JsonValue>> = HashMap::new();
        if let Some(obj) = params.as_object() {
            for (k, v) in obj.iter() {
                if let Some(arr) = v.as_array() {
                    cached_arrays.insert(k.clone(), arr.clone());
                }
            }
        }

        let mut result_map = serde_json::Map::new();

        for entry in &self.response_entries {
            match entry {
                ResponseEntry::BlockWords { name, le } => {
                    let arr = cached_arrays.get(name).cloned().unwrap_or_default();
                    let mut out_blocks: Vec<JsonValue> = Vec::new();
                    for block in arr.iter() {
                        let count = block.get("count").and_then(|v| v.as_u64()).ok_or(MelsecError::Protocol(format!("missing count in block {}", name)))? as usize;
                        let bytes_needed = count * 2;
                        if offset + bytes_needed > bytes.len() { return Err(MelsecError::Protocol("response too short for word block".into())); }
                        let mut words = Vec::new();
                        for i in 0..count {
                            let b0 = bytes[offset + i*2];
                            let b1 = bytes[offset + i*2 + 1];
                            let val = if *le {
                                u16::from_le_bytes([b0, b1])
                            } else {
                                u16::from_be_bytes([b0, b1])
                            } as u32;
                            words.push(JsonValue::from(val));
                        }
                        offset += bytes_needed;
                        out_blocks.push(JsonValue::Array(words));
                        // If this block targets a bit-device (e.g. M) and returned a single word,
                        // decode that word into 16 booleans and expose under 'bit_blocks' for callers
                        // that expect M0..M15 mapping. The device_code may be present in the block
                        // entry or provided at top-level in params; check both.
                        let dc_opt = block.as_object()
                            .and_then(|o| o.get("device_code").and_then(|v| v.as_u64()))
                            .or_else(|| params.get("device_code").and_then(|v| v.as_u64()));
                        if let Some(dc) = dc_opt {
                            if let Some(dev) = crate::device::device_by_code(dc as u8) {
                                use crate::device::DeviceType;
                                if dev.category == DeviceType::Bit && count == 1 {
                                    // take last pushed block
                                    if let Some(JsonValue::Array(last_block)) = out_blocks.last() {
                                        if last_block.len() == 1 {
                                            if let Some(numv) = last_block[0].as_u64() {
                                                let w = numv as u16;
                                                let mut bits_arr: Vec<JsonValue> = Vec::with_capacity(16);
                                                for i in 0..16 {
                                                    let bit = ((w >> i) & 0x01) != 0;
                                                    bits_arr.push(JsonValue::Bool(bit));
                                                }
                                                if let Some(existing) = result_map.get_mut("bit_blocks") {
                                                    if let JsonValue::Array(arr_blocks) = existing {
                                                        arr_blocks.push(JsonValue::Array(bits_arr));
                                                    }
                                                } else {
                                                    result_map.insert("bit_blocks".to_string(), JsonValue::Array(vec![JsonValue::Array(bits_arr)]));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    result_map.insert(name.clone(), JsonValue::Array(out_blocks));
                }
                ResponseEntry::BlockBitsPacked { name, lsb_first } => {
                    let arr = cached_arrays.get(name).cloned().unwrap_or_default();
                    let mut out_blocks: Vec<JsonValue> = Vec::new();
                    for block in arr.iter() {
                        let count = block.get("count").and_then(|v| v.as_u64()).ok_or(MelsecError::Protocol(format!("missing count in block {}", name)))? as usize;
                        let bytes_needed = (count + 7) / 8;
                        if offset + bytes_needed > bytes.len() { return Err(MelsecError::Protocol("response too short for bit block".into())); }
                        let mut bits: Vec<JsonValue> = Vec::new();
                        for i in 0..count {
                            let byte_idx = offset + (i / 8);
                            let bit_idx = i % 8;
                            let b = bytes[byte_idx];
                            let bit = if *lsb_first {
                                ((b >> bit_idx) & 0x01) != 0
                            } else {
                                // msb-first: map i=0.. to bits 7..0
                                let msb_idx = 7 - bit_idx;
                                ((b >> msb_idx) & 0x01) != 0
                            };
                            bits.push(JsonValue::Bool(bit));
                        }
                        offset += bytes_needed;
                        out_blocks.push(JsonValue::Array(bits));
                    }
                    result_map.insert(name.clone(), JsonValue::Array(out_blocks));
                }
                ResponseEntry::BlockNibbles { name, high_first } => {
                    let arr = cached_arrays.get(name).cloned().unwrap_or_default();
                    let mut out_blocks: Vec<JsonValue> = Vec::new();
                    for block in arr.iter() {
                        let count = block.get("count").and_then(|v| v.as_u64()).ok_or(MelsecError::Protocol(format!("missing count in block {}", name)))? as usize;
                        let bytes_needed = (count + 1) / 2; // 2 nibbles per byte
                        if offset + bytes_needed > bytes.len() { return Err(MelsecError::Protocol("response too short for nibble block".into())); }
                        let mut nibbles: Vec<JsonValue> = Vec::new();
                        let mut produced = 0usize;
                        for i in 0..bytes_needed {
                            let b = bytes[offset + i];
                            if *high_first {
                                // high nibble first
                                if produced < count {
                                    let high = ((b >> 4) & 0x0F) as u8;
                                    nibbles.push(JsonValue::Bool(high != 0));
                                    produced += 1;
                                }
                                if produced < count {
                                    let low = (b & 0x0F) as u8;
                                    nibbles.push(JsonValue::Bool(low != 0));
                                    produced += 1;
                                }
                            } else {
                                // low nibble first
                                if produced < count {
                                    let low = (b & 0x0F) as u8;
                                    nibbles.push(JsonValue::Bool(low != 0));
                                    produced += 1;
                                }
                                if produced < count {
                                    let high = ((b >> 4) & 0x0F) as u8;
                                    nibbles.push(JsonValue::Bool(high != 0));
                                    produced += 1;
                                }
                            }
                        }
                        offset += bytes_needed;
                        out_blocks.push(JsonValue::Array(nibbles));
                    }
                    result_map.insert(name.clone(), JsonValue::Array(out_blocks));
                }
            }
        }

        Ok(JsonValue::Object(result_map))
    }
}

fn write_n_bytes(out: &mut Vec<u8>, n: usize, mut v: u64, le: bool) {
    // write least-significant n bytes in given endianness
    let mut tmp = vec![0u8; n];
    for i in 0..n {
        tmp[i] = (v & 0xFF) as u8;
        v >>= 8;
    }
    if le {
        out.extend_from_slice(&tmp);
    } else {
        tmp.reverse();
        out.extend_from_slice(&tmp);
    }
}

// helpers
// build_requestの引数に渡すJSON作成をサポートするヘルパーメソッド群
pub fn create_read_words_params(device: &str, count: u16) -> JsonValue {
    use crate::device::parse_device_and_address;
    let mut params = serde_json::Map::new();
    // parse device like "D500" into (Device, addr)
    if let Ok((_dev, addr)) = parse_device_and_address(device) {
        params.insert("start_addr".to_string(), JsonValue::Number(serde_json::Number::from(addr as u64)));
    }
    // device code (numeric)
    if let Ok((dev, _)) = parse_device_and_address(device) {
        params.insert("device_code".to_string(), JsonValue::Number(serde_json::Number::from(dev.device_code_q() as u64)));
    }
    params.insert("count".to_string(), JsonValue::Number(serde_json::Number::from(count)));
    // Provide response block descriptor so parse_response can split incoming bytes.
    // commands.toml for read_words uses "data_blocks" as response name.
    let mut block = serde_json::Map::new();
    block.insert("count".to_string(), JsonValue::Number(serde_json::Number::from(count as u64)));
    params.insert("data_blocks".to_string(), JsonValue::Array(vec![JsonValue::Object(block)]));
    JsonValue::Object(params)
}
#[allow(dead_code)]
pub fn create_read_bits_params(device: &str, count: u16) -> JsonValue {
    use crate::device::parse_device_and_address;
    let mut params = serde_json::Map::new();
    if let Ok((_dev, addr)) = parse_device_and_address(device) {
        params.insert("start_addr".to_string(), JsonValue::Number(serde_json::Number::from(addr as u64)));
    }
    if let Ok((dev, _)) = parse_device_and_address(device) {
        params.insert("device_code".to_string(), JsonValue::Number(serde_json::Number::from(dev.device_code_q() as u64)));
    }
    params.insert("count".to_string(), JsonValue::Number(serde_json::Number::from(count)));
    // Provide response block descriptor for bit blocks
    let mut block = serde_json::Map::new();
    block.insert("count".to_string(), JsonValue::Number(serde_json::Number::from(count as u64)));
    // Insert both 'bit_blocks' and 'data_blocks' so parse_response can find the
    // descriptor regardless of command response naming (some commands use
    // 'data_blocks' for nibble responses).
    params.insert("bit_blocks".to_string(), JsonValue::Array(vec![JsonValue::Object(block.clone())]));
    params.insert("data_blocks".to_string(), JsonValue::Array(vec![JsonValue::Object(block)]));
    JsonValue::Object(params)
}
pub fn create_write_words_params(device: &str, values: &[u16]) -> JsonValue {
    use crate::device::parse_device_and_address;
    let mut params = serde_json::Map::new();
    if let Ok((_dev, addr)) = parse_device_and_address(device) {
        params.insert("start_addr".to_string(), JsonValue::Number(serde_json::Number::from(addr as u64)));
    }
    if let Ok((dev, _)) = parse_device_and_address(device) {
        params.insert("device_code".to_string(), JsonValue::Number(serde_json::Number::from(dev.device_code_q() as u64)));
    }
    params.insert("count".to_string(), JsonValue::Number(serde_json::Number::from(values.len())));
    let vals_json: Vec<JsonValue> = values.iter().map(|&v| JsonValue::Number(serde_json::Number::from(v))).collect();
    // 'data' matches request_format key in commands.toml for write_words
    params.insert("data".to_string(), JsonValue::Array(vals_json));
    JsonValue::Object(params)
}
#[allow(dead_code)]
pub fn create_write_bits_params(device: &str, values: &[bool]) -> JsonValue {
    use crate::device::parse_device_and_address;
    let mut params = serde_json::Map::new();
    if let Ok((_dev, addr)) = parse_device_and_address(device) {
        params.insert("start_addr".to_string(), JsonValue::Number(serde_json::Number::from(addr as u64)));
    }
    if let Ok((dev, _)) = parse_device_and_address(device) {
        params.insert("device_code".to_string(), JsonValue::Number(serde_json::Number::from(dev.device_code_q() as u64)));
    }
    params.insert("count".to_string(), JsonValue::Number(serde_json::Number::from(values.len())));
    // Pack booleans into 4-bit nibbles high-first per point.
    // Each pair of points becomes one byte: first point -> high nibble, second -> low nibble.
    // This matches observed PLC behavior (e.g. values [true,false,true,...] -> bytes 0x10, 0x10...).
    let mut payload_bytes: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i < values.len() {
        let high = if values[i] { 1u8 } else { 0u8 };
        let low = if i + 1 < values.len() { if values[i+1] { 1u8 } else { 0u8 } } else { 0u8 };
        let byte = (high << 4) | (low & 0x0F);
        payload_bytes.push(byte);
        i += 2;
    }
    let payload_json: Vec<JsonValue> = payload_bytes.iter().map(|b| JsonValue::Number(serde_json::Number::from(*b))).collect();
    params.insert("payload".to_string(), JsonValue::Array(payload_json));
    JsonValue::Object(params)
}

// NOTE: low-first 4-bit packer removed — use `create_write_4bit_params_high_first` or
// build a request via the registry and send using `write_bits` (booleans) or low-level
// request assembly when raw 4-bit payloads are required.

/// Variant of `create_write_4bit_params` that packs points high-nibble first.
/// Each point in `values` becomes a nibble; the first point in a pair is placed
/// in the high nibble (bits 7..4) and the second point in the low nibble (bits 3..0).
pub fn create_write_4bit_params_high_first(device: &str, values: &[u8]) -> JsonValue {
    use crate::device::parse_device_and_address;
    let mut params = serde_json::Map::new();
    if let Ok((_dev, addr)) = parse_device_and_address(device) {
        params.insert("start_addr".to_string(), JsonValue::Number(serde_json::Number::from(addr as u64)));
    }
    if let Ok((dev, _)) = parse_device_and_address(device) {
        params.insert("device_code".to_string(), JsonValue::Number(serde_json::Number::from(dev.device_code_q() as u64)));
    }
    params.insert("count".to_string(), JsonValue::Number(serde_json::Number::from(values.len())));
    // Pack nibbles high-first
    let mut payload_bytes: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i < values.len() {
        let high = values[i] & 0x0F;
        let low = if i + 1 < values.len() { values[i+1] & 0x0F } else { 0 };
        let byte = (high << 4) | low;
        payload_bytes.push(byte);
        i += 2;
    }
    let payload_json: Vec<JsonValue> = payload_bytes.iter().map(|b| JsonValue::Number(serde_json::Number::from(*b))).collect();
    params.insert("payload".to_string(), JsonValue::Array(payload_json));
    JsonValue::Object(params)
}

/// Unpack a payload where each point is represented by 4 bits (nibble).
/// Returns a Vec<u8> of length `count` with values 0..15.
#[allow(dead_code)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const EXAMPLE: &str = r#"
[[command]]
id = "read_blocks"
    name = { jp = "複数ブロック一括読出し", en = "ReadMultipleBlocks" }
command_code = 0x0120
subcommand = 0x0000
request_format = ["command:2be", "subcommand:2be", "word_block_count:1", "bit_block_count:1"]
response_format = ["word_blocks:blocks_words_le", "bit_blocks:blocks_bits_packed"]

[[command.block_templates]]
name = "word_block"
repeat_field = "word_block_count"
fields = ["start_addr:3le", "device_code:1", "count:2le"]

[[command.block_templates]]
name = "bit_block"
repeat_field = "bit_block_count"
fields = ["start_addr:3le", "device_code:1", "count:2le"]
"#;

    #[test]
    fn test_build_and_parse_block_request() {
        let reg = CommandRegistry::from_str(EXAMPLE).expect("load");
    let spec = reg.get(Command::ReadBlocks).expect("spec");

        // params: two word blocks (counts 2 and 4), one bit block (count 5)
        let params = json!({
            "word_blocks": [
                { "start_addr": 100u64, "device_code": 0xA8u64, "count": 2u64 },
                { "start_addr": 200u64, "device_code": 0xA8u64, "count": 4u64 }
            ],
            "bit_blocks": [
                { "start_addr": 300u64, "device_code": 0x9Cu64, "count": 5u64 }
            ]
        });

    let req = spec.build_request(&params, None).expect("build req");
    // header: command(2le)=0x0120, sub(2le)=0x0000, word_block_count=2, bit_block_count=1
    // command/subcommand are little-endian per commands.toml semantics
    assert_eq!(req[0], 0x20);
    assert_eq!(req[1], 0x01);
    assert_eq!(req[2], 0x00);
    assert_eq!(req[3], 0x00);
        assert_eq!(req[4], 2u8);
        assert_eq!(req[5], 1u8);

        // craft a response: words first
        let mut resp: Vec<u8> = Vec::new();
        // word block 0: count=2 words -> provide 2 words: 0x1122, 0x3344 little-endian per parser assumption
        resp.extend_from_slice(&[0x22,0x11, 0x44,0x33]);
        // word block 1: count=4 words
        resp.extend_from_slice(&[0x01,0x02, 0x03,0x04, 0x05,0x06, 0x07,0x08]);
        // bit block: count=5 -> 1 byte, bitpacked LSB-first: e.g. bits 10110 -> 0b01101 = 0x0D
        resp.push(0x0D);

        let parsed = spec.parse_response(&params, &resp).expect("parse");
        // check structure
        let wb = parsed.get("word_blocks").and_then(|v| v.as_array()).expect("wb arr");
        assert_eq!(wb.len(), 2);
        let first_words = wb[0].as_array().unwrap();
        assert_eq!(first_words.len(), 2);
        assert_eq!(first_words[0].as_u64().unwrap(), 0x1122);
        let bb = parsed.get("bit_blocks").and_then(|v| v.as_array()).expect("bb arr");
        assert_eq!(bb.len(), 1);
        let bits = bb[0].as_array().unwrap();
        assert_eq!(bits.len(), 5);
        // bit 0 is LSB of 0x0D = 1
        assert_eq!(bits[0].as_bool().unwrap(), true);
    }

    #[test]
    fn test_parse_nibbles_response() {
        let toml = r#"
[[command]]
id = "read_bits"
command_code = 0x0401
subcommand = 0x0001
request_format = ["command:2be", "subcommand:2be", "start_addr:3le", "device_code:1", "count:2le"]
response_format = ["data_blocks:blocks_nibbles:high"]
"#;
        let reg = CommandRegistry::from_str(toml).expect("load toml");
        let spec = reg.get(Command::ReadBits).expect("spec");

        // params: single nibble block count=4
        let params = serde_json::json!({"data_blocks": [{"count": 4u64}], "start_addr": 0u64, "device_code": 0x90u64, "count": 4u64});

    // craft response bytes: two bytes, both 0x10 to represent [1,0,1,0]
    let resp_bytes: Vec<u8> = vec![0x10u8, 0x10u8];

    let parsed = spec.parse_response(&params, &resp_bytes).expect("parse");
    let db = parsed.get("data_blocks").and_then(|v| v.as_array()).expect("arr");
    let arr = db[0].as_array().unwrap();
    assert_eq!(arr.len(), 4);
    assert_eq!(arr[0].as_bool().unwrap(), true);
    assert_eq!(arr[1].as_bool().unwrap(), false);
    assert_eq!(arr[2].as_bool().unwrap(), true);
    assert_eq!(arr[3].as_bool().unwrap(), false);
    }

    #[test]
    fn test_parse_nibbles_response_observed() {
        // Using same command definition as production for read_bits (high nibble first)
        let toml = r#"
[[command]]
id = "read_bits"
command_code = 0x0401
subcommand = 0x0001
request_format = ["command:2be", "subcommand:2be", "start_addr:3le", "device_code:1", "count:2le"]
response_format = ["data_blocks:blocks_nibbles:high"]
"#;
        let reg = CommandRegistry::from_str(toml).expect("load toml");
        let spec = reg.get(Command::ReadBits).expect("spec");

        // params: single nibble block count=11
        let params = serde_json::json!({"data_blocks": [{"count": 11u64}], "start_addr": 20u64, "device_code": 0x90u64, "count": 11u64});

        // craft response bytes: six bytes of 0x10 -> high nibble=1, low=0 repeating
        let resp_bytes: Vec<u8> = vec![0x10u8; 6];

        let parsed = spec.parse_response(&params, &resp_bytes).expect("parse");
        let db = parsed.get("data_blocks").and_then(|v| v.as_array()).expect("arr");
        let arr = db[0].as_array().unwrap();
        assert_eq!(arr.len(), 11);
        for i in 0..11 {
            let expected = i % 2 == 0;
            assert_eq!(arr[i].as_bool().unwrap(), expected, "mismatch at index {}", i);
        }
    }

    #[test]
    fn test_create_write_4bit_params() {
    // low-first packer removed; use the high-first helper to construct payloads or
    // write booleans via McClient::write_bits in normal cases.
    }

    #[test]
    fn test_unpack_4bit_payload() {
        // bytes: 0x21, 0x03 -> values: [1,2,3]
        let out = unpack_4bit_payload(&[0x21u8, 0x03u8], 3);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0], 1u8);
        assert_eq!(out[1], 2u8);
        assert_eq!(out[2], 3u8);
    }

    #[test]
    fn test_build_request_device_category_restriction() {
        // build a write_bits command spec and attempt to target a word device (D=0xA8)
        let toml = r#"
[[command]]
id = "write_bits"
command_code = 0x1401
subcommand = 0x0001
device_family = "Bit"
request_format = ["command:2be", "subcommand:2be", "start_addr:3le", "device_code:1", "count:2le", "payload:rest"]
response_format = ["data_blocks:blocks_bits_packed"]
"#;
        let reg = CommandRegistry::from_str(toml).expect("load toml");
        let spec = reg.get(Command::WriteBits).expect("spec");

        // params with device_code = 0xA8 (D) which is a Word device in devices.toml
        let params = serde_json::json!({"start_addr": 0u64, "device_code": 0xA8u64, "count": 2u64, "payload": [1u64, 0u64]});
        let res = spec.build_request(&params, None);
        assert!(res.is_err(), "expected build_request to reject a word device for write_bits");
    }

    #[test]
    fn test_block_level_device_family_mismatch() {
        // command-level Any, but block template declares Bit; passing a Word device_code should be rejected
        let toml = r#"
[[command]]
id = "write_blocks"
command_code = 0x1406
subcommand = 0x0000
request_format = ["command:2be", "subcommand:2be", "word_block_count:1", "bit_block_count:1"]
response_format = ["word_blocks:blocks_words_le", "bit_blocks:blocks_bits_packed"]

[[command.block_templates]]
name = "bit_block"
repeat_field = "bit_block_count"
fields = ["start_addr:3le", "device_code:1", "count:2le"]
device_family = "Bit"
"#;
        let reg = CommandRegistry::from_str(toml).expect("load toml");
        let spec = reg.get(Command::WriteBlocks).expect("spec");

        // provide a bit_block entry that targets device_code 0xA8 (D = Word)
        let params = serde_json::json!({
            "bit_blocks": [ { "start_addr": 0u64, "device_code": 0xA8u64, "count": 1u64 } ],
        });
        let res = spec.build_request(&params, None);
        assert!(res.is_err(), "expected build_request to reject block device mismatch (bit block -> word device)");
    }

    #[test]
    fn test_block_level_device_family_override_ok() {
        // command-level Bit, but block template declares Word and we pass a Word device -> should succeed
        let toml = r#"
[[command]]
id = "write_blocks"
command_code = 0x1406
subcommand = 0x0000
device_family = "Bit"
request_format = ["command:2be", "subcommand:2be", "word_block_count:1", "bit_block_count:1"]
response_format = ["word_blocks:blocks_words_le", "bit_blocks:blocks_bits_packed"]

[[command.block_templates]]
name = "word_block"
repeat_field = "word_block_count"
fields = ["start_addr:3le", "device_code:1", "count:2le"]
device_family = "Word"
"#;
        let reg = CommandRegistry::from_str(toml).expect("load toml");
        let spec = reg.get(Command::WriteBlocks).expect("spec");

        // provide a word_block entry that targets device_code 0xA8 (D = Word)
        let params = serde_json::json!({
            "word_blocks": [ { "start_addr": 0u64, "device_code": 0xA8u64, "count": 1u64 } ],
        });
        let res = spec.build_request(&params, None);
        assert!(res.is_ok(), "expected build_request to accept block device override to Word");
    }

    #[test]
    fn test_read_words_accepts_bit_device() {
        let toml = r#"
[[command]]
id = "read_words"
command_code = 0x0401
subcommand = 0x0000
device_family = "Any"
request_format = ["command:2be", "subcommand:2be", "start_addr:3le", "device_code:1", "count:2le"]
response_format = ["data_blocks:blocks_words_le"]
"#;
        let reg = CommandRegistry::from_str(toml).expect("load toml");
        let spec = reg.get(Command::ReadWords).expect("spec");

        // use helper to create params for bit device M0
        let params = create_read_words_params("M0", 2);
        let res = spec.build_request(&params, None);
        assert!(res.is_ok(), "read_words should accept bit device (M)");
    }

    #[test]
    fn test_write_words_accepts_bit_device() {
        let toml = r#"
[[command]]
id = "write_words"
command_code = 0x1401
subcommand = 0x0000
device_family = "Any"
request_format = ["command:2be", "subcommand:2be", "start_addr:3le", "device_code:1", "count:2le", "data:words_le"]
response_format = ["data_blocks:blocks_words_le"]
"#;
        let reg = CommandRegistry::from_str(toml).expect("load toml");
        let spec = reg.get(Command::WriteWords).expect("spec");

        // create write params targeting M0 (bit device) but providing word data
        let params = create_write_words_params("M0", &[0x1234u16, 0x5678u16]);
        let res = spec.build_request(&params, None);
        assert!(res.is_ok(), "write_words should accept bit device (M)");
    }

    #[test]
    fn test_word_device_does_not_create_bit_blocks() {
        // Ensure that when the target device is a Word device (e.g. D / device_code 0xA8),
        // parse_response does not inject a 'bit_blocks' entry.
        let toml = r#"
[[command]]
id = "read_words"
command_code = 0x0401
subcommand = 0x0000
request_format = ["command:2be", "subcommand:2be", "start_addr:3le", "device_code:1", "count:2le"]
response_format = ["data_blocks:blocks_words_le"]
"#;
        let reg = CommandRegistry::from_str(toml).expect("load toml");
        let spec = reg.get(Command::ReadWords).expect("spec");

        // params: single word block targeting device code 0xA8 (D = Word)
        let params = serde_json::json!({"data_blocks": [{"count": 1u64, "device_code": 0xA8u64}], "start_addr": 0u64, "device_code": 0xA8u64, "count": 1u64});

        // craft response: one little-endian word 0x1234
        let resp: Vec<u8> = vec![0x34u8, 0x12u8];

        let parsed = spec.parse_response(&params, &resp).expect("parse");
        // data_blocks should exist
        assert!(parsed.get("data_blocks").is_some(), "expected data_blocks present");
        // bit_blocks must NOT be injected for a word device
        assert!(parsed.get("bit_blocks").is_none(), "bit_blocks should not be present for word device responses");
    }


}
