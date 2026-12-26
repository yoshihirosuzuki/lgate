# lgate への貢献

To propose a change, open or pick an issue, branch from `main`, run `just check`, and open a pull request. Report a vulnerability as [SECURITY.md](SECURITY.md) describes, not in a public issue. The rest of this file is in Japanese.

不具合の報告、要望、質問の出し先は [SUPPORT.md](SUPPORT.md) にあります。

## 変更を提案する

1. [lgate の issue](https://github.com/yoshihirosuzuki/lgate/issues) に変更の内容を書くか、すでにある issue を選びます。
2. `main` からブランチを作って変更し、`just check` を実行します。
3. 利用者に影響する変更なら、[CHANGELOG.md](CHANGELOG.md) の「Unreleased」に書き足します。
4. PR を作ります。CI が成功すると、マージできるようになります。

`just check` は、フォーマット、lint、テスト、依存関係の脆弱性を検査します。実行には次のものが必要です。

- [mise.toml](mise.toml) に書いたバージョンの Rust。[mise](https://mise.jdx.dev/) を使っていれば、`mise install` で入ります
- [just](https://just.systems/)
- cargo-audit (`cargo install cargo-audit --locked` で入ります)
- ネットワーク接続 (脆弱性のデータベースを毎回取得します)

次のファイルを変えたときは、生成されるファイルも更新し、一緒にコミットしてください。

| 変えたファイル | 実行するコマンド | 更新されるファイル |
|---|---|---|
| `.github/workflows/` の `uses:` | [`gh actions-lock`](https://github.com/github/gh-actions-lock) | `.github/workflows/actions.lock` |
| `dist-workspace.toml`、`.github/build-setup.yml` | [`dist generate`](https://axodotdev.github.io/cargo-dist/)、続けて `gh actions-lock` | `.github/workflows/release.yml`、`.github/workflows/actions.lock` |

`gh actions-lock` は GitHub CLI の拡張機能で、`gh extension install github/gh-actions-lock` で入ります。`gh actions-lock` は `.github/workflows/lockfile-check.yml` に、`dist` は `dist-workspace.toml` に書いたバージョンを使ってください。

## CLD2 の表を作り直す

`src/cld2/tables/` のファイルのうち、`mod.rs` 以外は、`tools/cld2-tablegen` が CLD2 の C++ のソースから作ります。`tools/cld2-tablegen` を変えたときは、次の手順で作り直します。

まず、CLD2 のソースを取得します。

```sh
mkdir -p tmp
curl -fL -o tmp/cld2-sys-1.0.2.crate https://static.crates.io/crates/cld2-sys/cld2-sys-1.0.2.crate
echo 'bfbb85e425a2c4287874ade9656bd7114f28978e7165dc600ae233467c0b808f  tmp/cld2-sys-1.0.2.crate' | shasum -a 256 -c -
tar -xzf tmp/cld2-sys-1.0.2.crate -C tmp
export CLD2_INTERNAL_DIR="$PWD/tmp/cld2-sys-1.0.2/cld2/internal"
```

次に、表を作り直します。

```sh
cargo run -p cld2-tablegen -- "$CLD2_INTERNAL_DIR" src/cld2/tables
git status --short src/cld2/tables
```

`git status` が何も出力しなければ、作り直した表はコミット済みの表と同じです。

表を書き換えずに、コミット済みの表と同じになるかだけを確かめるには、次のテストを実行します。

```sh
cargo test -p cld2-tablegen -- --ignored
```

## Rust のバージョンを上げる

`mise.toml` の Rust を更新する PR は、[Renovate](https://docs.renovatebot.com/) が作ります。1.100 から 1.101 のようにマイナーバージョンが上がる PR では、CI が失敗します。`Cargo.toml` の `rust-version` と、README の「Cargo でビルドする」に書いたバージョンも同じマイナーバージョンに直し、その PR にコミットを足してください。

## リリースする (メンテナー向け)

`v0.1.0` のようなタグをプッシュすると、GitHub Actions が macOS (arm64 と x86_64)、Linux (arm64 と x86_64)、Windows (x86_64) の実行ファイルとインストーラーを作って GitHub Releases に公開し、crates.io にも公開します。crates.io に公開したバージョンは消せないので、タグをプッシュする前に、次の準備と確認をします。手順の `0.1.0` は例なので、リリースするバージョンに置き換えてください。

### 1. バージョンを決めて `main` に入れる

次の変更を PR で `main` に入れます。

- `Cargo.toml` の `version` をリリースするバージョンにし、`cargo check` を実行して `Cargo.lock` も更新する
- `CHANGELOG.md` の「Unreleased」の見出しは残し、その内容を、`## [0.1.0] - 2027-01-31` のようにバージョンと日付を書いた新しい見出しの下に移す
- `CHANGELOG.md` の末尾にある「Unreleased」のリンクを次のように書き換え、リリースするバージョンのリンクを足す

  ```markdown
  [Unreleased]: https://github.com/yoshihirosuzuki/lgate/compare/v0.1.0...HEAD
  [0.1.0]: https://github.com/yoshihirosuzuki/lgate/releases/tag/v0.1.0
  ```

- README の「インストール」にあるコマンドのバージョン (2 つのインストーラーの URL、`cargo install`、`git clone`) を、リリースするバージョンに書き換える

### 2. すべての OS と CPU でテストする

まず、`main` を最新にし、リリースするコミットを確かめます。

```sh
git switch main
git pull
git rev-parse HEAD
```

このあとの手順は、すべてこのコミットで行います。タグをプッシュするまで、`git pull` は実行しないでください。

次に、`main` でワークフロー「verify」を実行します。このワークフローは、実行ファイルを公開する OS と CPU の 5 つの組み合わせすべてで、リリース用のビルドと全テストを実行します。

```sh
gh workflow run verify.yml --ref main
```

[verify の実行の一覧](https://github.com/yoshihirosuzuki/lgate/actions/workflows/verify.yml)を開き、すべてのジョブが成功したことと、実行されたコミットが `git rev-parse HEAD` の出力と同じことを確かめます。コミットが違うときは、`main` を最新にするところからやり直します。

### 3. 手元で dry-run する

公開せずに、配布するファイルを手元で作ります。[dist](https://axodotdev.github.io/cargo-dist/) と [cargo-about](https://github.com/EmbarkStudios/cargo-about) が必要です。それぞれ、`dist-workspace.toml` と `.github/build-setup.yml` に書いたバージョンを使ってください。

```sh
dist plan
mkdir -p target
cargo about generate --locked --fail -o target/THIRD-PARTY-LICENSES.txt about.hbs
dist build
cargo publish --dry-run -p lgate --locked
```

`dist plan` は、リリースするバージョンと、公開するファイルの一覧を表示します。`dist build` は、手元の OS 用のファイルを `target/distrib/` に作ります。できた実行ファイルで次のコマンドを実行し、`ja` と出力されることを確かめます。

```sh
target/distrib/lgate-*/lgate detect これは日本語で書いた短い文章です。
```

### 4. 最初のリリースだけ、crates.io に手動で公開する

GitHub Actions は、crates.io の Trusted Publishing を使って公開します。Trusted Publishing は、crates.io に最初のバージョンを公開するまで設定できません。そのため、最初のバージョンだけは手動で公開します。

```sh
cargo login
cargo publish -p lgate --locked
```

手動で公開したバージョンのタグをプッシュしても、GitHub Actions は crates.io への公開を省くだけで、失敗しません。

### 5. 公開の設定を確かめる

リポジトリの管理者がプッシュしたタグからだけ公開できるように、GitHub と crates.io に次の設定があることを確かめます。なければ、GitHub、crates.io の順に設定します。

GitHub の lgate の Settings:

- 「Environments」に `crates-io` という environment がある。「Deployment branches and tags」は「Selected branches and tags」で、タグの `v*` だけを登録している。ほかの「Deployment protection rules」は設定していない
- 「Rulesets」に、すべてのタグを対象にした ruleset がある。「Enforcement status」は「Active」で、「Restrict creations」「Restrict updates」「Restrict deletions」を有効にし、「Bypass list」にはリポジトリの管理者だけを登録している

crates.io の lgate の Settings にある「Trusted Publishing」:

- 次の内容の設定が 1 つだけある
  - Repository owner: `yoshihirosuzuki`
  - Repository name: `lgate`
  - Workflow filename: `release.yml`
  - Environment name: `crates-io`
- 「Require trusted publishing for all new versions」を有効にしている。有効にすると、API トークンでは公開できなくなる

### 6. タグをプッシュする

テストしたコミットにタグを付け、プッシュします。タグをプッシュできるのは、リポジトリの管理者だけです。タグの名前は、必ず `v` で始めます。`0.1.0` のようなタグをプッシュすると、GitHub Releases には公開されますが、crates.io には公開されません。

```sh
git tag v0.1.0
git push origin v0.1.0
```

ワークフロー「Release」が成功したことと、GitHub Releases と crates.io に新しいバージョンがあることを確かめます。crates.io への公開だけが失敗したときは、原因を直してから、失敗したジョブを GitHub の画面で再実行します。

## ライセンス

送っていただいた変更は、変更した場所と同じライセンスで公開します。`src/cld2/` は Apache License 2.0、それ以外は MIT License と Apache License 2.0 の両方です。
