// MC3E定義モジュール

// Q用のMC3E定義
// 
// ■要求伝文
// ヘッダ サブヘッダ アクセス経路 要求データ長 監視タイマ 要求データ
// ※要求データ長は、監視タイマを含む要求データの長さでバイト数が入る（2バイト）
// 
// ■応答伝文(正常終了: 応答データあり)
// ヘッダ サブヘッダ アクセス経路 応答データ長 終了コード 応答データ
// ※応答データ長は、終了コードを含む応答データの長さでバイト数が入る（2バイト）
//
// ■応答伝文(正常終了: 応答データなし)
// ヘッダ サブヘッダ アクセス経路 応答データ長 終了コード
// ※応答データ長は、終了コードのバイト数が入る（2バイト）
// 
// ■応答伝文(異常終了)
// ヘッダ サブヘッダ アクセス経路 応答データ長 終了コード エラー情報
// ※応答データ長は、終了コードとエラー情報を合わせた長さのバイト数が入る（2バイト）
// 
// ヘッダはEthernetのヘッダです。通常は自動的に付加されるので、アプリケーション層では意識しません。
// サブヘッダはMC3Eの識別子で、要求伝文では[0x50, 0x00]、応答伝文では[0xD0, 0x00]の固定値です。
// アクセス経路は5バイトで、PLCへのルーティング情報を含みます。(5バイト固定)
// 監視タイマは要求伝文にのみ含まれ、PLC側での処理時間の上限を指定します。
// 要求データはコマンド、サブコマンド、先頭デバイスアドレス、デバイスコード、データ数で構成されます。
// 応答データは、正常終了時には要求に対するデータが、異常終了時にはエラー情報が含まれます。
// 
// アクセス経路
// MC3Eでは、アクセス経路は5バイトで構成され、以下の情報を含みます。
// - 1バイト目: ネットワーク番号 
// - 2バイト目: PC番号 (接続局(自局)にアクセスする場合は0xFF)
// - 3～4バイト目: 要求先ユニットIO番号 (通常は0x03)
// - 5バイト目: 要求先ユニット局番号 (通常は0x00)
//
// ネットワーク番号
// 接続局(自局)にアクセスする場合は0x00を指定します。
// ネットワーク経由の他局にアクセスする場合は、アクセス先のネットワーク番号を指定します。(0x01～0xEF)
// 
// PC番号
// 接続局(自局)にアクセスする場合は0xFFを指定します
// ネットワーク経由の他局にアクセスする場合は、接続先の局番を指定します。(0x00～0x78)
//
// 要求先ユニットIO番号
// 通常は0x03FFを指定します。
//  二重化システムのCPUユニットにアクセスする場合は、
// 制御系CPUユニットが0x03D0、待機系CPUユニットが0x03D1
// A系CPUユニットが0x03D2、B系CPUユニットが0x03D3を指定します。
//
// 要求先ユニット局番号
// 通常は0x00を指定します。
// 
// ■コマンド一覧
// 
// - ワード単位の一括読み出しの要求データ
//   コマンド: 0x0104 
//   サブコマンド: 0x0000(Qシリーズの例) 0x0200(Rシリーズの例)
//   先頭デバイス番号: 0x0000(Qシリーズの例) 0x00000000(Rシリーズの例)
//   デバイスコード: 0xA8(Qシリーズの例) 0x00A8(Rシリーズの例)
//   デバイス点数: 先頭デバイスから何点読みだすか指定する 0x0A00(10点の例) ワードデバイスの場合1~960点 ダブルワードデバイスの場合1~480点 ビットデバイスの場合1~960ワード分1~15360点
//
// - ワード単位の一括読み出しの応答データ
//   読み出しデータ: 指定された点数分のデバイスデータがワード単位で格納される(可変長)
// 
// - ビット単位の一括読み出しの要求データ
//   コマンド: 0x0104 
//   サブコマンド: 0x0100(Qシリーズの例) 0x0300(Rシリーズの例)
//   デバイスコード: 0x90(Qシリーズの例) 0x0090(Rシリーズの例)
//   先頭デバイス番号: 0x0000(Qシリーズの例) 0x00000000(Rシリーズの例)
//   デバイス点数: 先頭デバイスから何点読みだすか指定する 0x0A00(10点の例) 読みだせる点数1~7168点
// 
// - ビット単位の一括読み出しの応答データ
//   読み出しデータ: 指定された点数分のデバイスデータがビット単位で格納される(4点読みだした場合は2バイトで格納される)(可変長)
// 
// - ワード単位の一括書き込みの要求データ
//   コマンド: 0x0114
//   サブコマンド: 0x0000(Qシリーズの例) 0x0200(Rシリーズの例)
//   先頭デバイス番号: 0x0000(Qシリーズの例) 0x00000000(Rシリーズの例)
//   デバイスコード: 0xA8(Qシリーズの例) 0x00A8(Rシリーズの例)
//   デバイス点数: 先頭デバイスから何点書き込むか指定する 0x0A00(10点の例) ワードデバイスの場合1~960点 ダブルワードデバイスの場合1~480点 ビットデバイスの場合1~960ワード分1~15360点
//   書き込みデータ: 指定された点数分のデータを16進数で指定します(可変長)
// 
// - ワード単位の一括書き込みの応答データ
//   応答データは存在しない
//
// - ビット単位の一括書き込みの要求データ
//   コマンド: 0x0114
//   サブコマンド: 0x0100(Qシリーズの例) 0x0300(Rシリーズの例)
//   先頭デバイス番号: 0x0000(Qシリーズの例) 0x00000000(Rシリーズの例)
//   デバイスコード: 0x90(Qシリーズの例) 0x0090(Rシリーズの例)
//   デバイス点数: 先頭デバイスから何点書き込む指定する 0x0A00(10点の例) 書き込める点数1~7168点
//   書き込みデータ: 指定された点数分のデータをビット単位で指定します(4点書き込む場合は2バイトで指定 5点書き込む場合は3バイトで指定(バイト単位になるため))(可変長)
// 
// - ビット単位の一括書き込みの応答データ
//   応答データは存在しない
// 
// 

// 要求電文の構築や応答電文の解析を行うモジュール
// NOTE: imports for read/write helpers were removed because submodules are not implemented.
// pub mod read;
// pub mod write;
// NOTE: read/write submodules are not implemented as separate files in this tree.
// MC3Eヘッダ定義
pub const MC3E_HEADER_SIZE: usize = 11; // ヘッダサイズ
pub const MC3E_SUBHEADER_REQUEST: [u8; 2] = [0x50, 0x00]; // 要求サブヘッダ
pub const MC3E_SUBHEADER_RESPONSE: [u8; 2] = [0xD0, 0x00]; // 応答サブヘッダ
// MC4E support: subheader for request frames that include a serial number
pub const MC4E_HEADER_SIZE: usize = 15;
pub const MC4E_SUBHEADER_REQUEST: [u8; 2] = [0x54, 0x00];
pub const MC4E_SUBHEADER_RESPONSE: [u8; 2] = [0xD4, 0x00]; // 応答サブヘッダ
// アクセス経路デフォルト値
pub const MC3E_ACCESS_PATH_DEFAULT: [u8; 5] = [0x00, 0xFF, 0xFF, 0x03, 0x00]; // ネットワーク番号0x00、PC番号0xFF、IO番号0x03FF、局番号0x00
// MC3Eコマンド定義 (値は protocol spec の 2-byte field; builder uses little-endian encoding)
pub const MC3E_CMD_READ_WORD: u16 = 0x0104; // ワード単位読み出しコマンド (LE bytes: 04 01)
pub const MC3E_CMD_WRITE_WORD: u16 = 0x0114; // ワード単位書き込みコマンド (LE bytes: 14 01)
pub const MC3E_CMD_READ_BIT: u16 = 0x0104; // ビット単位読み出しコマンド (LE bytes: 04 01)
pub const MC3E_CMD_WRITE_BIT: u16 = 0x0114; // ビット単位書き込みコマンド (LE bytes: 14 01)
// MC3Eサブコマンド定義
pub const MC3E_SUBCMD_Q_WORD: u16 = 0x0000; // Qシリーズワード単位
pub const MC3E_SUBCMD_Q_BIT: u16 = 0x0100; // Qシリーズビット単位
pub const MC3E_SUBCMD_R_WORD: u16 = 0x0200; // Rシリーズワード単位
pub const MC3E_SUBCMD_R_BIT: u16 = 0x0300; // Rシリーズビット単位

// MC3Eエラーコード定義 後で追加予定
// Placeholder / canonical end-code constants. Add or replace with full table later.
pub const MC3E_END_OK: u16 = 0x0000;
pub const MC3E_END_ERROR_GENERAL: u16 = 0x0001;
pub const MC3E_END_ERROR_ILLEGAL_DATA: u16 = 0x0002;
pub const MC3E_END_ERROR_DEVICE_NOT_FOUND: u16 = 0x0003;

/// Return a short static name for a known end-code, or None if unknown.
pub fn end_code_name(code: u16) -> Option<&'static str> {
	match code {
		MC3E_END_OK => Some("OK"),
		MC3E_END_ERROR_GENERAL => Some("GENERAL_ERROR"),
		MC3E_END_ERROR_ILLEGAL_DATA => Some("ILLEGAL_DATA"),
		MC3E_END_ERROR_DEVICE_NOT_FOUND => Some("DEVICE_NOT_FOUND"),
		_ => None,
	}
}

// 再エクスポート: 詳細なエラーコード表を別ファイルで提供
// `src/error_codes.rs` に定義した説明付きコードを公開します。
pub use crate::error_codes::*;