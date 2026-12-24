# lgate

[![License: (MIT OR Apache-2.0) AND Apache-2.0](https://img.shields.io/badge/license-(MIT_OR_Apache--2.0)_AND_Apache--2.0-blue.svg)](#ライセンス)
[![Latest release](https://img.shields.io/github/v/release/yoshihirosuzuki/lgate)](https://github.com/yoshihirosuzuki/lgate/releases/latest)
[![CI](https://github.com/yoshihirosuzuki/lgate/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/yoshihirosuzuki/lgate/actions/workflows/ci.yml)

lgate is a Claude Code Stop hook that keeps Claude's replies in the languages you choose. When it finds a reply written in another language, it blocks the reply so that Claude rewrites it. Install it with one of the commands below. The rest of this README is in Japanese.

lgate は、Claude Code の応答を指定した言語に保つための Stop フックです。応答が指定した言語以外で書かれていると判定すると、応答をブロックし、Claude に書き直させます。

## なぜ使うか

CLAUDE.md で応答の言語を指定しても、Claude はほかの言語で応答することがあります。そのたびに言い直しを頼むのは手間です。

lgate は Stop フックなので、CLAUDE.md の指示と違って、Claude が応答を終えるたびに実行されます。指定した言語以外と判定した応答があれば、言い直しを頼まなくても、lgate が Claude に書き直しを求めます。

## 仕組み

言語の判定には、言語判定ライブラリ [CLD2](https://github.com/CLD2Owners/cld2) を Rust に移植したものを使います。判定は手元で完結し、応答の内容をどこにも送りません。

lgate は 1 つの実行ファイルだけで動き、Python や Node.js などのランタイムを必要としません。フックの設定に絶対パスで書けば、どのディレクトリで Claude Code を起動しても同じ lgate が動きます。

`lgate detect` で、文章の言語コードを調べられます。使い方は `lgate --help` で確認できます。

## ほかの方法との比較

lgate と、ほかの 6 つの方法 (Stop フック 1 つ、言語判定ライブラリ 5 つ) を比べました。ライブラリは、それぞれを組み込んだ小さな Stop フックを作り、lgate と同じく、コードブロックなどを除いた文章を渡しました。

Claude が実際に書いた応答 200 件 (日本語 195 件、英語 5 件) を、日本語だけを許可して判定させました。lgate は日本語の応答を 1 件もブロックせず、英語の応答はすべてブロックしました。ほかの方法で違ったのは、franc が日本語の応答を 1 件ブロックしたことだけです。この 200 件は、作者の会話の記録から選んだもので、公開していません。Claude の応答全般を代表するものでもありません。

フックの実行にかかる時間は lgate がいちばん短く、1 回あたり 1.2 ms でした。次の表は、フックが起動してから終わるまでの時間の中央値です (Apple M4 の Mac)。言語判定ライブラリを使うフックの時間には、モデルの読み込みも含まれます。

| 方法 | 版 | 実装の言語 | 1 回の実行にかかる時間 |
|---|---|---|---|
| lgate | 0.1.0 | Rust | 1.2 ms |
| [lingua-go](https://github.com/pemistahl/lingua-go) | 1.4.0 | Go | 2.5 ms |
| [lingua-rs](https://github.com/pemistahl/lingua-rs) | 1.8.0 | Rust | 7.3 ms |
| [minorun365/claude-code-japanese-guard](https://github.com/minorun365/claude-code-japanese-guard) | コミット 3e7531b | Python | 18 ms |
| [franc](https://github.com/wooorm/franc) | 6.2.0 | JavaScript | 33 ms |
| [fastText](https://github.com/facebookresearch/fastText) | 0.9.2 (lid.176.bin) | C++ | 43 ms |
| [langid.py](https://github.com/saffsd/langid.py) | 1.1.6 | Python | 630 ms |

## 限界

- 1〜2 語の英語の応答の一部は、言語を判定できずに通します (`Done.` や `Tests passed.` など)。
- 日本語の語句を引用した英語の応答を、日本語と判定して通すことがあります (`I rewrote the section 「インストール」.` など)。
- lgate はユーザーのプロンプトを読みません。ユーザーが英語での応答を頼んでも、日本語だけを許可していれば、英語の応答はブロックします。
- コードブロックの中は判定しないので、そこに書かれた文章は、指定した言語以外でも通します。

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

### 動作を調べる

lgate が応答をどう判定したかを知りたいときは、`command` に `--debug` を足し、ログを書くファイルを絶対パスで指定します。`--debug` は、0.1.0 より後のバージョンで使えます。ファイルはなければ作られますが、ディレクトリは先に作っておいてください。

```json
"command": "/path/to/lgate --lang ja --debug /path/to/lgate.jsonl"
```

Claude が応答を終えるたびに、判定の結果が 1 行の JSON でログに書き足されます。たとえば、ブロックした応答だけを見るには、次のコマンドを実行します。

```sh
jq 'select(.result == "blocked")' /path/to/lgate.jsonl
```

`result` の値の意味は次のとおりです。

| `result` | 意味 |
|---|---|
| `allowed` | 指定した言語だったので通した |
| `blocked` | 指定した言語ではなかったのでブロックした |
| `undetermined` | 言語を判定できなかったので通した |
| `not_judged` | Stop フックによって続いたターン (書き直した応答など) か、本文のないターンだったので、判定せずに通した |
| `error` | フックの入力を読めないか、入力に誤りがあったので通した |

判定した言語は `detected` に、`--lang` で指定した言語は `allowed` に、言語コードで書かれます。`not_judged` と `error` のときは、理由が `reason` に書かれ、Claude Code の画面にも出ます。

ログに応答の本文は書きません。どの応答かを知りたいときは、`~/.claude/projects/` の下にある会話の記録 (トランスクリプト) `<session_id の値>.jsonl` を開き、`promptId` がログの `prompt_id` と同じ行を探してください。応答は、その行よりあとにあります。

lgate はログの古い行を消しません。調べ終わったら、`--debug` の指定とログのファイルを消してください。

## 質問と貢献

質問、不具合の報告、要望の出し先は [SUPPORT.md](SUPPORT.md) に、変更を提案する手順は [CONTRIBUTING.md](CONTRIBUTING.md) にあります。参加するときは、[行動規範](CODE_OF_CONDUCT.md)を守ってください。

## ライセンス

`src/cld2/` 以外のコードは、[MIT License](LICENSE-MIT) と [Apache License 2.0](LICENSE-APACHE) のどちらかを選んで利用できます。

`src/cld2/` は、[CLD2](https://github.com/CLD2Owners/cld2) の C++ のコードとテーブルを Rust に書き直したもので、Apache License 2.0 に従います。CLD2 のライセンスは [src/cld2/LICENSE](src/cld2/LICENSE) にあります。

## 脆弱性の報告

脆弱性は公開の issue に書かず、[SECURITY.md](SECURITY.md) の手順で報告してください。
