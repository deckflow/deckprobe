<div align="center">

# DeckProbe

[English](../../../README.md) · [简体中文](../../../docs/i18n/zh-CN/README.md) · **日本語** · [한국어](../../../docs/i18n/ko/README.md)

**ドキュメントのための ffprobe。**

PDF、Microsoft Office、Apple iWork のファイルをローカルで調べ、結果の根拠を JSON で確認できます。

[![CI](https://github.com/deckflow/deckprobe/actions/workflows/ci.yml/badge.svg)](https://github.com/deckflow/deckprobe/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-2f80ed.svg)](../../../LICENSE)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg)](https://www.rust-lang.org/)

[CLI](../../../docs/CLI-REFERENCE.md) · [Agent Skills](../../../skills/README.md) · [MCP](../../../packages/mcp/README.md) · [ブラウザで試す](https://deckflow.github.io/deckprobe/) · [Releases](https://github.com/deckflow/deckprobe/releases)

</div>

スライドは全部で何枚か。3 枚目に画像はいくつあるか。どのオブジェクトが同じ画像を参照しているか。DeckProbe では、ファイル全体、スライドの内容、個々のオブジェクトの順に調査を深められます。Office の起動、ページの描画、ファイルのアップロードは不要です。

## クイックスタート

Node.js 20 以降で、ファイル名を手元のものに置き換えて実行します。初回はパッケージとネイティブの依存ファイルをダウンロードします。

```sh
npx -y deckprobe -t page_count report.pdf
npx -y deckprobe -t slide_count -C slide_count=exact deck.pptx
```

2 番目のコマンドは、プレゼンテーションのスライド一覧に基づく正確な枚数を求めます。スライドが 2 枚のテストファイルで得られた結果です。 `results["powerpoint.slide_count"]`

```json
{
  "target": "powerpoint.slide_count",
  "status": "resolved",
  "value": 2,
  "confidence": "exact",
  "confidence_score": 1.0,
  "path": "powerpoint.presentation_xml",
  "source": "ppt/presentation.xml"
}
```

グローバルにインストールしてから、`targets pptx` で `slide_summary` が使えるか確認してください。リリース版に含まれていない場合は、リポジトリのルートで `cargo install --locked --path crates/deckprobe-cli` を実行します。

```sh
npm install -g deckprobe
deckprobe targets pptx
deckprobe -t author -o modified_at report.docx
deckprobe --slides 3 --view values deck.pptx
deckprobe --slides 3 -t slide_objects -o slide_summary,slide_count deck.pptx
```

`-t` は必須項目、`-o` は選択済みの処理で取得できる追加項目です。最後のコマンドでは、3 枚目のオブジェクトを調べる際に、同じ処理でそのスライドの集計と全体の枚数も返せます。同じ画像を 2 回配置すると 2 件と数えます。レイアウトやマスターから継承した図形は集計の対象外です。

### 拡張子がない場合や誤っている場合

DeckProbe はファイルの先頭を読み、コンテナ内のメインパート、ルートオブジェクト、ストリームを調べて形式を判定します。PPTX を `renamed.docx` に改名しても、PowerPoint のスライド数を取得できます。次の問い合わせには `driver.profile` を使います。内部の情報が矛盾し、形式を一つに絞れない場合はエラーを返します。

```sh
deckprobe -t slide_count - < deck.pptx
deckprobe -t format_profile,extension_matches,slide_count --view values renamed.docx
```

拡張子がない場合は `EXTENSION_MISSING`、内容と一致しない場合は `EXTENSION_MISMATCH` が記録されます。`-f pptx` で内容が PPTX であることを、`--require-extension-match` で拡張子が内容と一致することを確認できます。`--strict` は必須項目を取得できたかどうかをチェックします。

`deckprobe formats` または MCP の `list_formats` で `detection.policy` が `content_first` であることを確認してください。ローカルビルドを使う場合は `DECKPROBE_MCP_BIN` に実行ファイルの絶対パスを指定します。

## ベンチマーク

100 枚のスライドを持つ合成データで、3 種類の情報を同時に取得しても、オブジェクト一覧だけを取得した場合と処理経路は同じでした。追加の展開量は **0 バイト**です。

| クエリ | 中央値 | p95 | 展開バイト数 |
| --- | ---: | ---: | ---: |
| スライド総数 | 3.335 ms | 4.377 ms | 3,353 |
| 50 枚目の集計 | 3.395 ms | 3.780 ms | 18,152 |
| 全 100 枚の集計 | 5.188 ms | 5.533 ms | 165,068 |
| 50 枚目のオブジェクト一覧 | 3.457 ms | 3.944 ms | 18,152 |
| 一覧、集計、総数を同時に取得 | 3.490 ms | 4.568 ms | 18,152 |

macOS arm64 のリリースビルドを使用しました。各スライドには画像要素が 20 個あり、画像データ自体は含みません。各項目を 1 回実行してから、別プロセスで 30 回、CLI の起動から JSON のデコードまでを測定しました。この環境と合成データでの測定値で、インストールと MCP 通信は含みません。

```sh
cargo build --locked --release -p deckprobe
python3 scripts/bench_slides.py
```

## 対応形式と調査範囲

| 形式 | 取得可能な項目数 | 例 |
| --- | ---: | --- |
| PDF | 35 | ページ数、リンク、添付ファイル、署名 |
| DOCX | 37 | 段落、表、コメント、描画オブジェクトの位置 |
| XLSX | 40 | シート、表示状態、グラフ、ピボットテーブル |
| PPTX | 45 | 各スライドの集計、オブジェクト階層、アニメーション |

項目数は全レベルの共通項目と明示的に指定する一覧を含みます。ファイルによっては取得できない項目があります。旧形式の Office の基本メタデータと、ZIP/IWA 形式の Keynote、Numbers、Pages にも対応しています。XLSB は形式の識別のみです。

```sh
deckprobe formats
deckprobe targets pptx | jq '[.targets[] | select(.applicable)] | length'
deckprobe --plan -t @summary deck.pptx
deckprobe -t hidden_slide_count deck.pptx
deckprobe --slides 3 -t slide_motion deck.pptx
```

## 結果の読み方

PDF の暗号化、開くためのパスワードの要否、ページツリーの読み取り可否は別々に確認できます。確認できないページ数は不明のままです。

`deckprobe -t encrypted,password_protected,page_tree_readable,page_count input.pdf`

[4 つの設計原則](../../../docs/PROBE-DESIGN.md)は、時間内での信頼性、3 段階の調査、読み取りの再利用、段階的な予算調整です。PDF 全体が必要な場合、既定のメタデータ予算は 16 MiB・500 ミリ秒から最大 128 MiB・900 ミリ秒まで拡張されます。明示した上限が優先されます。 読み取りを共有しても、任意項目のためだけに高負荷な走査や再解析は行いません。

調査範囲とリソースの上限は別々に指定します。1 枚のオブジェクトは短時間で読めても、非表示のスライド数を求めるには全スライドの確認が必要です。`header`、`metadata`、`deep` で処理経路と既定の上限を選び、`--timeout-ms` で制限時間を指定し、`--telemetry` で所要時間を確認します。

- `exact` は根拠となる構造を直接読み取った値です。`high` にはアプリが保存した古い統計値が含まれる場合があります。`confidence_score` は固定のスコアで、正答率を示すものではありません。
- `partial` の場合は `execution.unresolved_targets` を確認し、取得できた値を利用します。`--strict` では必須項目を取得できないと終了コード `5` を返します。不明な件数をゼロと解釈しないでください。
- 一覧を利用する前に `complete` と `selection.unavailable` を確認します。マクロは実行しません。検査結果だけではファイルの安全性を保証できません。

[JSON Schema](../../../docs/deckprobe-report.schema.json) · [CLI](../../../docs/CLI-REFERENCE.md) · [Benchmark](../../../scripts/bench_slides.py)

## エージェントとアプリへの組み込み

Agent Skill のインストール先を事前に確認できます。複数ファイルの一括処理には JSONL が使えます。

```sh
deckprobe install --skills --dry-run --pretty
deckprobe install --skills
printf '%s\n' '{"path":"report.pdf"}' '{"path":"deck.pptx"}' | deckprobe --jsonl -t @summary
```

MCP を利用する場合、サンプルのパスをアクセスを許可するディレクトリの絶対パスに置き換えます。`list_targets` で項目を確認してから `probe` または `probe_batch` を呼び出します。

```json
{
  "mcpServers": {
    "deckprobe": {
      "command": "npx",
      "args": ["-y", "@deckprobe/mcp"],
      "env": { "DECKPROBE_MCP_ROOTS": "/absolute/path/to/project" }
    }
  }
}
```

JavaScript SDK は `npm install deckprobe` でインストールできます。ブラウザでは WebAssembly でローカルファイルを読み取れます。大きなファイルには Worker を推奨します。

[Node.js / WebAssembly](../../../packages/sdk/js/README.md) · [MCP](../../../packages/mcp/README.md) · [インストールガイド](../../../docs/INSTALLATION.md)

## 開発と貢献

```sh
cargo build --locked -p deckprobe
cargo test --locked --workspace
```

不具合の報告にはバージョン、コマンド、期待する結果、機密情報を除いた最小の再現ファイルを添えてください。脆弱性は非公開で報告してください。

[CONTRIBUTING](../../../CONTRIBUTING.md) · [SECURITY](../../../SECURITY.md) · [CHANGELOG](../../../CHANGELOG.md)

## ライセンス

DeckProbe · [Apache-2.0](../../../LICENSE) · [NOTICE](../../../NOTICE)

MCP Server · [MIT](../../../packages/mcp/LICENSE)

[英語版と技術リファレンス](../../../README.md)
