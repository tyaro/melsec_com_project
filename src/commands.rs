// MC3E commands and subcommands
pub const CMD_READ_WORDS: u16 = 0x0401;
pub const CMD_READ_BITS: u16 = 0x0401;
pub const CMD_WRITE_WORDS: u16 = 0x1401;
pub const CMD_WRITE_BITS: u16 = 0x1401;
// pub const CMD_RANDOM_READ: u16 = 0x0403;
// pub const CMD_RANDOM_WRITE: u16 = 0x1402;
// pub const CMD_BLOCKS_READ: u16 = 0x0406;
// pub const CMD_BLOCKS_WRITE: u16 = 0x1406;

// MELSEC Q/L series sub commands
pub const SUBCMD_Q_WORDS: u16 = 0x0000;
pub const SUBCMD_Q_BITS: u16 = 0x0100;

// MELSEC iQR series sub commands
pub const SUBCMD_R_WORDS: u16 = 0x0200;
pub const SUBCMD_R_BITS: u16 = 0x0300;
