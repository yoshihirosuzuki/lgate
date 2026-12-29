# 変更履歴

Notable changes to lgate, in Japanese. The format is based on [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html).

lgate の主な変更を記録します。形式は [Keep a Changelog 1.1.0](https://keepachangelog.com/ja/1.1.0/) に基づき、バージョン番号は [Semantic Versioning 2.0.0](https://semver.org/lang/ja/spec/v2.0.0.html) に従います。

## [Unreleased]

### 変更

- Cargo でビルドするには、Rust 1.101 以降が必要になる。これまでは、Rust 1.100 以降でビルドできた

## [0.2.1] - 2026-12-27

### 修正

- 言語を判定できない応答を、フックがブロックせずに通す。これまでは、「⚠️ `make test`」のような一部の応答をブロックしていた
- `--debug` のログをほかのプロセスがロックしていても、フックが止まらないようにする。1 秒待ってもロックが解けなければ、ログを書くのをやめ、そのことを Claude Code の画面に出す。応答をブロックするかどうかは変わらない。これまでは、ロックが解けるまで待ち続けていた

## [0.2.0] - 2026-12-24

### 追加

- `--debug <ファイル>`: フックの判定の結果をファイルに書き足し、エラーの理由と判定しなかった理由を Claude Code の画面に出す

### 変更

- フックの入力に真偽値の `stop_hook_active` がないときも、応答があれば、エラーにせずに言語を判定する
- フックの入力に `last_assistant_message` があり、その値が文字列でも `null` でもないときは、`stop_hook_active` が `true` でもエラーにする

### 修正

- 構造化出力だけを返すターンのように、フックの入力に `last_assistant_message` がないとき、エラーにせずに通す

## [0.1.0] - 2026-12-22

### 追加

- Claude Code の Stop フック: 応答の言語が `--lang` で指定した言語のどれでもないと判定すると、応答をブロックして書き直させる
- `lgate detect`: 渡した文章の言語コードを出力する
- `lgate --version`: lgate のバージョンを出力する

[Unreleased]: https://github.com/yoshihirosuzuki/lgate/compare/v0.2.1...HEAD
[0.2.1]: https://github.com/yoshihirosuzuki/lgate/releases/tag/v0.2.1
[0.2.0]: https://github.com/yoshihirosuzuki/lgate/releases/tag/v0.2.0
[0.1.0]: https://github.com/yoshihirosuzuki/lgate/releases/tag/v0.1.0
