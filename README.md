# melsec_mc

三菱電機 PLC と Ethernet（MC プロトコル）でやり取りするための Rust ライブラリ（スケルトン）です。

現在このリポジトリが提供するもの:
- 非同期 TCP トランスポート（Tokio ベース）と簡易クライアントラッパー
- エラー型定義
- 生のフレーム送受信を行うサンプル

注: 高レベルな MC プロトコルのエンコード/デコード（バッチ読書き等）は今後の作業です。

## クイックスタート

1. ビルド:

```powershell
cargo build
```

2. サンプルを実行（PLC の IP/ポートやバイト列を適宜変更してください）:

```powershell
cargo run --example simple
```

## リリース v0.2.0

このリポジトリは `v0.2.0` タグが付与されています。変更の詳細は `CHANGELOG.md` を参照してください（プロトコル定数名の整理、2 バイト長プレフィックス処理の削除、ビットパッキングの修正、サンプルの更新など）。

GitHub Release を作成済みです。crates.io に公開されたら通常の依存指定で使えますが、公開前でもタグを指定して git 経由で利用できます:

```toml
[dependencies]
melsec_mc = { git = "https://github.com/tyaro/melsec_com", tag = "v0.2.0" }
```
## ライブラリとして使う

このクレートは他の Rust プロジェクトから利用できます。主な使い方は 2 通りです。

- crates.io から（公開後）:

`Cargo.toml` に追加します:

```toml
[dependencies]
melsec_mc = "0.2.0"
```

- Git リポジトリから（開発中に便利）:

```toml
[dependencies]
melsec_mc = { git = "https://github.com/tyaro/melsec_com", tag = "v0.2.0" }
```

基本的な使用例（async, Tokio ランタイム）:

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

### ワンショットヘルパー

短いスクリプトや一度だけ実行するコマンド向けに、接続を開いて単一の操作を実行し、接続を閉じるワンショットのヘルパー関数を提供しています。これらはクレートから再エクスポートされており、CLI 的な用途に便利です。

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

本ライブラリは MC4E 形式（サブヘッダ 0x54 / 0xD4）を基本的にサポートしています。MC4E ではリクエストと応答を対応付けるために 2 バイトのシリアルフィールドが含まれます。

- シリアルの自動付与: 送信する MC4E 要求のシリアルが 0（未設定）であれば、トランスポート層が自動で新しい u16 シリアルを割り当て、ペイロード内の該当バイトを書き換えて送信します。これによりサンプルでシリアルを書き忘れても問題になりません。
- TCP と UDP の違い: 多くの PLC は TCP 上で 2 バイト長プレフィックス無しの MC フレームを受け付けます。本ライブラリとサンプルはデフォルトで長さプレフィックス無しの生ペイロードを送信します（2 バイト長プレフィックスは使用しません）。

## read_4e サンプル

`examples/read_4e.rs` は MC4E の読み取りを試すためのサンプルです。使い方例:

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

サンプルは送信したペイロードと解析結果を表示します。MC4E ではライブラリが応答のシリアルを照合します（ペイロード内のシリアルまたは自動割当されたシリアルを使用します）。

## sled DB およびウォッチャー

ランタイムでデバイスコードマッピングを上書きしたい場合、組み込みの `sled` DB をオプションで使用できます。

- プログラムから DB を開く例:

```rust
// DB ファイルを一度開く
melsec_mc::sled_cache::open_sled_db("C:\\path\\to\\kv.db")?;
```

- 非同期のバックグラウンドウォッチャーを起動し、N 秒ごとにインメモリキャッシュを更新することができます。停止用ハンドルを返します:

```rust
// async コンテキスト内
let client = melsec_mc::MelsecClient::connect("192.168.1.40:4020").await?;
let watcher = client.start_sled_watcher(5).await?; // 5 秒ごとに更新

// 後でウォッチャーを停止する
watcher.stop().await?;
```

## 今後の作業
- MC プロトコルのフレーム作成ヘルパー（サブヘッダ、コマンドコード、デバイスコードのエンコード）を実装する
- PLC やシミュレータを使ったユニットテスト／統合テストを追加する
- より高レベルな API（read_bits/read_words/write_bits/write_words）を追加する
