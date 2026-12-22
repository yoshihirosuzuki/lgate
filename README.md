# lgate

[![License: (MIT OR Apache-2.0) AND Apache-2.0](https://img.shields.io/badge/license-(MIT_OR_Apache--2.0)_AND_Apache--2.0-blue.svg)](#ライセンス)
[![Latest release](https://img.shields.io/github/v/release/yoshihirosuzuki/lgate)](https://github.com/yoshihirosuzuki/lgate/releases/latest)
[![CI](https://github.com/yoshihirosuzuki/lgate/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/yoshihirosuzuki/lgate/actions/workflows/ci.yml)

lgate is a Claude Code Stop hook that keeps Claude's replies in the languages you choose. When it finds a reply written in another language, it blocks the reply so that Claude rewrites it. Install it with one of the commands below. The rest of this README is in Japanese.

lgate は、Claude Code の応答を指定した言語に保つための Stop フックです。応答が指定した言語以外で書かれていると判定すると、応答をブロックし、Claude に書き直させます。

## インストール

macOS (arm64、x86_64)、Linux (arm64、x86_64)、Windows (x86_64) 用の実行ファイルがあります。どの環境でも、テストが通ることを確認しています。Claude Code に設定して動かすことは、macOS でのみ確認しています。

macOS と Linux では、次のコマンドを実行します。

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/yoshihirosuzuki/lgate/releases/download/v0.1.0/lgate-installer.sh | sh
```

Windows では、次のコマンドを実行します。

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/yoshihirosuzuki/lgate/releases/download/v0.1.0/lgate-installer.ps1 | iex"
```

実行ファイルは、ホームディレクトリの `.cargo/bin/lgate` (Windows では `.cargo\bin\lgate.exe`) に入ります。環境変数 `CARGO_HOME` を設定しているときは、そのディレクトリの `bin` に入ります。インストーラーは、このディレクトリを `PATH` に加えます。`lgate` を実行できないときは、ターミナルを開き直してください。

[リリースのページ](https://github.com/yoshihirosuzuki/lgate/releases)から実行ファイルをダウンロードすることもできます。

### Cargo でビルドする

Rust 1.100 以降が必要です。[crates.io](https://crates.io/crates/lgate) からインストールするには、次のコマンドを実行します。

```sh
cargo install lgate@0.1.0 --locked
```

リポジトリのソースからビルドするには、次のコマンドを実行します。`target/release/lgate` (Windows では `target/release/lgate.exe`) ができます。このあとの例の `lgate` は、このファイルのパスに読み替えてください。

```sh
git clone --branch v0.1.0 https://github.com/yoshihirosuzuki/lgate.git
cd lgate
cargo build --release --locked
```

## 設定

応答の言語が日本語以外だと判定したときにブロックする設定の例です。次の内容をユーザー設定 (`~/.claude/settings.json`) に加え、`/path/to/lgate` は、`/Users/alice/.cargo/bin/lgate` のような、lgate の実行ファイルの絶対パスに書き換えてください。

```json
{
  "hooks": {
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "/path/to/lgate --lang ja"
          }
        ]
      }
    ]
  }
}
```

`--lang` には、許可する言語を `ja` のような言語コードか、`Japanese` のような英語名で指定します。`--lang ja --lang en` のように複数指定すると、そのいずれかで書かれた応答を通します。指定できる言語は `lgate --help` で確認できます。

コードブロック、インラインコード、URL、`>` で始まる引用は、判定に含めません。指定した言語以外のまま残したい部分は、コードブロックに入れてください。

応答の言語を判定できないときは、ブロックしません。また、Stop フックがブロックしたあとに Claude が書き直した応答は、ブロックを繰り返さないように、判定せずに通します。

## 文章の言語を調べる

`lgate detect` は、渡した文章の言語コードを出力します。判定できないときは `und` を出力します。

```sh
$ lgate detect これは日本語で書いた短い文章です。
ja
$ echo 'This is a short sentence written in English.' | lgate detect
en
```

## バージョンと互換性

バージョン番号は [Semantic Versioning 2.0.0](https://semver.org/lang/ja/spec/v2.0.0.html) に従います。互換性を保つのは、次のものです。

- コマンドのオプション
- `--lang` に指定できる言語
- 標準入力で受け取る形
- `lgate detect` の出力の形
- フックが出力する JSON の形
- 終了コード

次のものは、互換性を保つ対象に含めません。

- どの言語と判定するか
- 書き直しを頼む文と、エラーの文面
- Rust のライブラリとしての関数

1.0.0 より前は、互換性を壊す変更をしたときにマイナーバージョンを上げます。バージョンごとの変更は [CHANGELOG.md](CHANGELOG.md) にあります。

## 質問と貢献

質問、不具合の報告、要望の出し先は [SUPPORT.md](SUPPORT.md) に、変更を提案する手順は [CONTRIBUTING.md](CONTRIBUTING.md) にあります。参加するときは、[行動規範](CODE_OF_CONDUCT.md)を守ってください。

## ライセンス

`src/cld2/` 以外のコードは、[MIT License](LICENSE-MIT) と [Apache License 2.0](LICENSE-APACHE) のどちらかを選んで利用できます。

`src/cld2/` は、[CLD2](https://github.com/CLD2Owners/cld2) の C++ のコードとテーブルを Rust に書き直したもので、Apache License 2.0 に従います。CLD2 のライセンスは [src/cld2/LICENSE](src/cld2/LICENSE) にあります。

## 脆弱性の報告

脆弱性は公開の issue に書かず、[SECURITY.md](SECURITY.md) の手順で報告してください。
