# lgate

lgate is a Claude Code Stop hook that keeps Claude's replies in the languages you choose. When it finds a reply written in another language, it blocks the reply so that Claude rewrites it. Build it from source with Cargo. The rest of this README is in Japanese.

lgate は、Claude Code の応答を指定した言語に保つための Stop フックです。応答が指定した言語以外で書かれていると判定すると、応答をブロックし、Claude に書き直させます。

## ビルド

Rust 1.100 以降が必要です。動作は macOS でのみ確認しています。

```sh
git clone https://github.com/yoshihirosuzuki/lgate.git
cd lgate
cargo build --release
```

ビルドすると `target/release/lgate` ができます。

## 設定

応答の言語が日本語以外だと判定したときにブロックする設定の例です。次の内容をユーザー設定 (`~/.claude/settings.json`) に加え、`/path/to/lgate` は lgate の実行ファイルの絶対パスに書き換えてください。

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

`--lang` には、許可する言語を `ja` のような言語コードか、`Japanese` のような英語名で指定します。`--lang ja --lang en` のように複数指定すると、そのいずれかで書かれた応答を通します。指定できる言語は `./target/release/lgate --help` で確認できます。

コードブロック、インラインコード、URL、`>` で始まる引用は、判定に含めません。指定した言語以外のまま残したい部分は、コードブロックに入れてください。

応答の言語を判定できないときは、ブロックしません。また、Stop フックがブロックしたあとに Claude が書き直した応答は、ブロックを繰り返さないように、判定せずに通します。

## 文章の言語を調べる

`lgate detect` は、渡した文章の言語コードを出力します。判定できないときは `und` を出力します。

```sh
$ ./target/release/lgate detect これは日本語で書いた短い文章です。
ja
$ echo 'This is a short sentence written in English.' | ./target/release/lgate detect
en
```

## ライセンス

`src/cld2/` 以外のコードは、[MIT License](LICENSE-MIT) と [Apache License 2.0](LICENSE-APACHE) のどちらかを選んで利用できます。

`src/cld2/` は、[CLD2](https://github.com/CLD2Owners/cld2) の C++ のコードとテーブルを Rust に書き直したもので、Apache License 2.0 に従います。CLD2 のライセンスは [src/cld2/LICENSE](src/cld2/LICENSE) にあります。

## 脆弱性の報告

脆弱性は公開の issue に書かず、[SECURITY.md](SECURITY.md) の手順で報告してください。
