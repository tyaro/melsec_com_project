use serde::Deserialize;
use serde_json::Value as JsonValue;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::error::MelsecError;

#[derive(Debug, Deserialize)]
struct CommandFile {
    #[serde(rename = "command")]
    pub commands: Vec<CommandSpecRaw>,
}

#[derive(Debug, Deserialize)]
pub struct CommandSpecRaw {
    pub id: String,
    pub name: Option<String>,
    pub command_code: u16,
    pub subcommand: Option<u16>,
    pub device_family: Option<String>,
    pub min_count: Option<u32>,
    pub max_count: Option<u32>,
    pub request_format: Vec<String>,
    pub response_format: Vec<String>,
    pub block_templates: Option<Vec<BlockTemplateRaw>>,
    pub examples: Option<HashMap<String, String>>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BlockTemplateRaw {
    pub name: String,
    pub repeat_field: String,
    pub fields: Vec<String>,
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
}

#[derive(Debug)]
pub struct CommandSpec {
    pub id: String,
    pub name: Option<String>,
    pub command_code: u16,
    pub subcommand: Option<u16>,
    pub request_fields: Vec<FieldSpec>,
    pub response_format: Vec<String>,
    pub response_entries: Vec<ResponseEntry>,
    pub block_templates: Vec<BlockTemplate>,
}

#[derive(Debug, Clone)]
pub enum ResponseEntry {
    BlockWords { name: String, le: bool },
    BlockBitsPacked { name: String, lsb_first: bool },
}

pub struct CommandRegistry {
    by_id: HashMap<String, CommandSpec>,
}

use once_cell::sync::OnceCell;

static GLOBAL_COMMAND_REGISTRY: OnceCell<CommandRegistry> = OnceCell::new();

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
                    bts.push(BlockTemplate {
                        name: btr.name,
                        repeat_field: btr.repeat_field,
                        fields,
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
                    other => return Err(MelsecError::Protocol(format!("unsupported response kind: {}", other))),
                }
            }

            let spec = CommandSpec {
                id: raw.id.clone(),
                name: raw.name,
                command_code: raw.command_code,
                subcommand: raw.subcommand,
                request_fields: req_fields,
                response_format: raw.response_format,
                response_entries: resp_entries,
                block_templates: bts,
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
                return Err(MelsecError::Protocol(format!("duplicate command id: {}", cmd.id)));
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
                        return Err(MelsecError::Protocol(format!("block template '{}' repeat_field '{}' not found in request_format for command {}", bt.name, bt.repeat_field, cmd.id)));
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
                    return Err(MelsecError::Protocol(format!("response_format name '{}' not found in request fields or block templates for command {}", name, cmd.id)));
                }
            }
        }
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&CommandSpec> {
        self.by_id.get(id)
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
    /// Build request bytes from params. params is a JSON object where arrays or objects
    /// are used for block templates (e.g. "word_blocks": [{...}, ...])
    pub fn build_request(&self, params: &JsonValue) -> Result<Vec<u8>, MelsecError> {
        let mut out: Vec<u8> = Vec::new();

        // helper to get value for a field name
        let get_num = |name: &str| -> Result<u64, MelsecError> {
            // special-case command/subcommand
            if name == "command" {
                return Ok(self.command_code as u64);
            }
            if name == "subcommand" {
                return Ok(self.subcommand.unwrap_or(0) as u64);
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
                    write_n_bytes(&mut out, *n, v, *le);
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
                            write_n_bytes(&mut out, *n, val, *le);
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const EXAMPLE: &str = r#"
[[command]]
id = "read_blocks"
name = "ReadMultipleBlocks"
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
        let spec = reg.get("read_blocks").expect("spec");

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

        let req = spec.build_request(&params).expect("build req");
        // header: command(2be)=0x0120, sub(2be)=0x0000, word_block_count=2, bit_block_count=1
        assert_eq!(req[0], 0x01);
        assert_eq!(req[1], 0x20);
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
}
