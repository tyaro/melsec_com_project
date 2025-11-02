# melsec_mc

三菱電機 PLC と Ethernet（MC プロトコル）でやり取りするための Rust ライブラリ（スケルトン）です。

現在このリポジトリが提供するもの:
- 非同期 TCP トランスポート（Tokio ベース）と簡易クライアントラッパー
- エラー型定義
- 生のフレーム送受信を行うサンプル

注: 高レベルな MC プロトコルのエンコード/デコード（バッチ読書き等）は今後の作業です。

## Quick start

1. Build:

```powershell
cargo build
```

2. Run example (adjust PLC IP/port and packet bytes):

```powershell
cargo run --example simple
```

## Release v0.2.0

This repository is now tagged as `v0.2.0`. See `CHANGELOG.md` for details about the changes in this release (protocol constant renames, removal of 2-byte length-prefix handling, bit-packing fixes, and examples updates).

A GitHub Release has been created for this tag. You can install the crate from crates.io when published, or depend on the git tag directly:

```toml
[dependencies]
melsec_mc = { git = "https://github.com/tyaro/melsec_com", tag = "v0.2.0" }
```
## Using as a library

This crate can be used from other Rust projects. Two common ways:

- From crates.io (when published):

Add to your `Cargo.toml`:

```toml
[dependencies]
melsec_mc = "0.2.0"
```

- From the Git repository (useful during development):

```toml
[dependencies]
melsec_mc = { git = "https://github.com/tyaro/melsec_com", tag = "v0.2.0" }
```

Basic usage example (async, Tokio runtime):

```rust
use melsec_mc::{MelsecClient, ConnectionTarget};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
	// Connect to PLC at 192.168.1.40:4020
	let mut client = MelsecClient::connect_with_timeout("192.168.1.40:4020", std::time::Duration::from_secs(5)).await?;
	// Optional: set a ConnectionTarget (access route / monitor timer) for convenience helpers
	let target = ConnectionTarget::direct("192.168.1.40:4020".to_string());
	client.set_target(target);

	// Read 3 bits from M10
	let bits = client.read_bits_for("M", 10, 3).await?;
	println!("bits: {:?}", bits);

	// Read 2 words from D100
	let words = client.read_words_for("D", 100, 2).await?;
	println!("words: {:?}", words);

	Ok(())
}
```

### Using an existing client for multiple operations

If your program performs several reads/writes in a row, create a single
`MelsecClient` and reuse it. This avoids reconnect overhead and lets you
reuse a `ConnectionTarget`.

```rust
use melsec_mc::{MelsecClient, ConnectionTarget, read_bits_with_client, write_words_with_client};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
	let target = ConnectionTarget::direct("192.168.1.40:4020".to_string());
	let mut client = MelsecClient::connect_with_target(&target, std::time::Duration::from_secs(5)).await?;
	client.set_target(target);

	// Multiple operations using the same client
	let bits = read_bits_with_client(&mut client, "M", 10, 3).await?;
	println!("bits: {:?}", bits);

	let values = vec![0x1122u16, 0x3344u16];
	write_words_with_client(&mut client, "D", 1000, &values).await?;

	Ok(())
}
```

### Using an existing MelsecClient (recommended for multiple operations)

If your program performs several operations in a row, create a single `MelsecClient`, set a `ConnectionTarget`, and reuse it for multiple reads/writes. This avoids reconnect overhead and keeps session-related behavior (MC4E serials, monitor timer) consistent.

```rust
use melsec_mc::{MelsecClient, ConnectionTarget};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
	let mut client = MelsecClient::connect_with_timeout("192.168.1.40:4020", std::time::Duration::from_secs(5)).await?;
	let target = ConnectionTarget::direct("192.168.1.40:4020".to_string());
	client.set_target(target);

	// reuse the same client for multiple operations
	let bits = client.read_bits_for("M", 10, 3).await?;
	println!("bits: {:?}", bits);

	let words = client.read_words_for("D", 100, 2).await?;
	println!("words: {:?}", words);

	Ok(())
}
```

### One-shot helpers

For quick scripts or one-off commands there are high-level helpers that open a connection, run a single operation, and close it. These are available as functions re-exported from the crate and are useful for CLI-like usage.

```rust
use melsec_mc::high_level;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
	let bits = high_level::read_bits("192.168.1.40:4020", "M", 10, 3, Some(5)).await?;
	println!("bits: {:?}", bits);
	Ok(())
}
```

## MC4E（拡張）に関する注意

本ライブラリは MC4E 形式（サブヘッダ 0x54 / 0xD4）の基本的な扱いを追加しています。MC4E では
リクエストと応答を一致させるために 2 バイトのシリアルフィールドが含まれます。

- シリアルの自動付与: 送信する MC4E 要求のシリアルが 0（未設定）の場合、トランスポート層が自動的に新しい u16 シリアルを割り当てて
	ペイロード内の該当バイトを書き換えてから送信します。これにより、サンプル等でシリアルを書き忘れても自動的に付与されます。
- TCP と UDP の違い: 多くの PLC は TCP 上で 2 バイト長プレフィックス無しの MC フレームを受け付けます。ライブラリとサンプルは
	デフォルトで長さプレフィックス無しの生ペイロードを送信します（2 バイト長プレフィックスは使いません）。

## read_4e サンプル

`examples/read_4e.rs` は MC4E の読み取りを試すための便利なサンプルです。使い方の例:

```powershell
# 単発読み出し（シリアルを指定する例）
cargo run --example read_4e -- tcp 192.168.1.140 10 1 1

# TCP 送信で 2 バイト長プレフィックスを付ける場合
cargo run --example read_4e -- tcp 192.168.1.140 10 1 1

# UDP で読み出す場合
cargo run --example read_4e -- udp 192.168.1.140 10 1 1

# 連続（順次）読み出し: アドレス 10 から 5 回の順次読み出し
cargo run --example read_4e -- tcp 192.168.1.140 10 1 0 seq:5

# 並列読み出し: 8 個の並列 MC4E リクエストを実行
cargo run --example read_4e -- tcp 192.168.1.140 10 1 0 parallel:8
```

サンプルは送信したペイロードと解析結果を表示します。MC4E ではライブラリが応答のシリアルを照合します（ペイロード内のシリアル
または自動割当されたシリアルを用います）。

## sled DB and watcher

You can optionally use an embedded sled DB to override device-code mappings at runtime.

- Open the DB from your program:

```rust
// open DB file (once)
melsec_mc::sled_cache::open_sled_db("C:\\path\\to\\kv.db")?;
```

- Start a background watcher (async) that refreshes the in-memory cache every N seconds and returns a handle you can stop:

```rust
// within an async context
let client = melsec_mc::MelsecClient::connect("192.168.1.40:4020").await?;
let watcher = client.start_sled_watcher(5).await?; // refresh every 5s

// later, to stop watcher gracefully
watcher.stop().await?;
```

## Next steps
- Implement MC Protocol framing helpers (subheader, command code, device code encoding)
- Add unit tests and integration tests with a PLC or simulator
- Add more high-level APIs: read_bits/read_words/write_bits/write_words
