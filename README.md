# lgate

lgate tells the language of a text. Its main use is a Claude Code Stop hook that blocks a reply when it can tell the reply's language and that language is none of the ones you choose. Build it from source with Cargo. The rest of this README is in Japanese.

lgate は、文章の言語を判定する CLI です。Claude Code の Stop の hook に入れ、Claude の返事が決めた言語で書かれているかを確かめるのに使います。hook から返事のたびに呼ぶので、軽く動くようにしています。

- `lgate --lang ja` のように確かめる言語を書くと、hook として動きます。hook の入力 (JSON) を標準入力で受け、返事の言語を見分けられ、それが `--lang` に書いたどの言語でもなければ、却下を返します。
- `lgate detect` は、渡した文章の言語を判定します。

## 組み立てる

Rust 1.100 以降が要ります。確かめているのは macOS だけです。

```sh
git clone https://github.com/yoshihirosuzuki/lgate.git
cd lgate
cargo build --release
```

組み立てたプログラムは `target/release/lgate` にできます。`PATH` の通った場所か、hook から呼べる場所に置いてください。

## 使い方

### 文章の言語を判定する

`lgate detect` は、引数の文章を空白でつないで判定します。引数が無ければ、標準入力を読みます。

```sh
$ lgate detect これは日本語で書いた短い文章です。
ja
$ echo 'This is a short sentence written in English.' | lgate detect
en
```

- 言語の名前を、BCP 47 の主言語の部分で 1 行に出す。見分けられないときは `und` を出す。
- コード、URL、パス、識別子と、`>` で始まる行は、判定に数えない。ただし、`foo`、`HTTP` のように英語の語と見分けられない識別子は数える。
- 判定に数える部分が 1,000,000 バイトを超えるときは、その先頭の 1,000,000 バイトまで (文字の途中では切らない) だけを判定する。
- 終了コードは 0。入力が UTF-8 でないときなど、入力が読めないときは 1 で終え、標準エラーに理由を書く。

### hook として動かす

`lgate --lang <言語>` は、Claude Code の Stop の hook の入力を標準入力で受け、`last_assistant_message` の返事を判定します。

- `--lang` に、確かめる言語を書く。`lgate detect` が出す名前 (`ja`) でも、IANA の言語の登録簿 (Language Subtag Registry) の英語名 (`Japanese`) でも書ける。英語名が複数ある言語は、どれでも書ける。大文字と小文字は区別しない。`und` は書けない。書ける名前は、`lgate --help` で見られる。
- `--lang` は複数書ける (`lgate --lang ja --lang en`)。
- 返事は、`lgate detect` と同じく判定する (判定に数えない部分と、1,000,000 バイトの限度も同じ)。
- 返事の言語を見分けられ、それが `--lang` に書いたどの言語でもなければ、却下の JSON (`{"decision":"block","reason":"..."}`) を標準出力に出す。`reason` は、`--lang` に `ja` を含むときは日本語で、ほかは英語で書く。通すときは何も出さない。
- `stop_hook_active` が true のときは、判定せずに通す。Stop の hook の却下で Claude が続けた返事を、却下し続けないため。
- 終了コードは、通すときも却下するときも 0。入力が JSON として読めないとき、`stop_hook_active` が真偽値でないとき (無いときを含む)、`stop_hook_active` が false で `last_assistant_message` が文字列でないとき (無いときを含む)、`--lang` を書いていないとき、`--lang` に知らない名前を書いたとき、知らない引数を書いたとき、標準入力が端末のときなどは 1 で終え、標準エラーに理由を書く。Claude Code は 1 を止めない誤りとして扱い、返事を通す。

ユーザー設定 (`~/.claude/settings.json`) に入れる例です。返事が日本語かを確かめます。`/path/to/lgate` は、lgate を置いた場所に書き換えてください。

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

### 使い方を見る

`lgate --help` (`-h`) は、使い方と、`--lang` に書ける言語の名前をすべて標準出力に出し、0 で終えます。名前と英語名が重なるときは名前を選びます (`ga` はアイルランド語です。`Ga` はガ語 `gaa` の英語名でもあります)。

標準入力が端末のまま hook として呼ぶと (`lgate` だけで呼んだときを含みます)、使い方を標準エラーに出し、1 で終えます。

`lgate detect` のあとに `-` で始まる引数 (`-` だけのものを含みます) を書くと、誤りとして 1 で終えます。ただし、`--help` と `-h` は使い方を出します。`-` で始まる文章を判定するときは、`lgate detect -- -文章` のように `--` のあとに書いてください。`--` のあとの引数は、`--help` も含めて、すべて文章として扱います。

## ライセンス

`src/cld2/` を除く lgate のコードは、[MIT License](LICENSE-MIT) か [Apache License 2.0](LICENSE-APACHE) の、どちらかを選んで使えます。

`src/cld2/` は、[CLD2](https://github.com/CLD2Owners/cld2) (Apache License 2.0) の C++ のコードと表を、Rust に書き直したものです。`src/cld2/` は、Apache License 2.0 の条件を受けます。CLD2 のライセンスは [src/cld2/LICENSE](src/cld2/LICENSE) にあります。CLD2 をもとにした各ファイルの頭には、CLD2 の著作権の表示を残しています。

## 脆弱性の報告

公開の issue には書かず、[SECURITY.md](SECURITY.md) の手順で報告してください。
