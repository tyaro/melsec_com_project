use serde::Deserialize;
use std::str::FromStr;


/// Centralized command id enum. These variant names are chosen to match the ids
/// used in `commands.toml` so serde can deserialize unit-variant strings like
/// "read_blocks" directly into `Command::read_blocks`.
#[derive(Debug, Deserialize, PartialEq, Eq, Hash, Clone)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    ReadWords,
    WriteWords,
    ReadBits,
    WriteBits,
    ReadRandomWords,
    WriteRandomWords,
    WriteRandomBits,
    ReadBlocks,
    WriteBlocks,
}
impl Command {
    pub fn as_str(&self) -> &'static str {
        match self {
            Command::ReadWords => "read_words",
            Command::WriteWords => "write_words",
            Command::ReadBits => "read_bits",
            Command::WriteBits => "write_bits",
            Command::ReadRandomWords => "read_random_words",
            Command::WriteRandomWords => "write_random_words",
            Command::WriteRandomBits => "write_random_bits",
            Command::ReadBlocks => "read_blocks",
            Command::WriteBlocks => "write_blocks",
        }
    }
    pub fn is_read(&self) -> bool {
        matches!(
            self,
            Command::ReadWords | Command::ReadBits | Command::ReadBlocks
        )
    }
    pub fn is_write(&self) -> bool {
        matches!(
            self,
            Command::WriteWords | Command::WriteBits | Command::WriteBlocks
        )
    }
    pub fn is_block_command(&self) -> bool {
        matches!(self, Command::ReadBlocks | Command::WriteBlocks)
    }
    pub fn is_word_command(&self) -> bool {
        matches!(self, Command::ReadWords | Command::WriteWords)
    }
}
impl FromStr for Command {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "read_words" => Ok(Command::ReadWords),
            "write_words" => Ok(Command::WriteWords),
            "read_bits" => Ok(Command::ReadBits),
            "write_bits" => Ok(Command::WriteBits),
            "read_blocks" => Ok(Command::ReadBlocks),
            "write_blocks" => Ok(Command::WriteBlocks),
            "read_random_words" => Ok(Command::ReadRandomWords),
            "write_random_words" => Ok(Command::WriteRandomWords),
            "write_random_bits" => Ok(Command::WriteRandomBits),
            other => Err(format!("unknown command id: {}", other)),
        }
    }
}

