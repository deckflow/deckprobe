<div align="center">

# DeckProbe

[English](../../../README.md) · **简体中文** · [日本語](../../../docs/i18n/ja/README.md) · [한국어](../../../docs/i18n/ko/README.md)

**文档界的 ffprobe。**

在本地探测 PDF、Microsoft Office 和 Apple iWork 文档。每个结果都能追溯到文件里的证据。

[![CI](https://github.com/deckflow/deckprobe/actions/workflows/ci.yml/badge.svg)](https://github.com/deckflow/deckprobe/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-2f80ed.svg)](../../../LICENSE)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg)](https://www.rust-lang.org/)

[CLI](../../../docs/CLI-REFERENCE.md) · [Agent Skills](../../../skills/README.md) · [MCP](../../../packages/mcp/README.md) · [在线体验](https://deckflow.github.io/deckprobe/) · [Releases](https://github.com/deckflow/deckprobe/releases)

</div>

这份演示文稿有多少页？第 3 页放了几张图？哪些对象引用了同一张图片？DeckProbe 支持文件级、内容级和对象级查询。无需启动 Office、渲染页面或上传文件。

## 快速开始

准备 Node.js 20 或更高版本，把示例文件名换成本地文件名。首次运行会下载软件包及其原生依赖。

```sh
npx -y deckprobe -t page_count report.pdf
npx -y deckprobe -t slide_count -C slide_count=exact deck.pptx
```

第二条命令要求从演示文稿的幻灯片列表获取精确页数。下面是两页测试文件返回的 `results["powerpoint.slide_count"]`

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

全局安装后可直接运行以下命令。请先用 `targets pptx` 确认当前版本支持 `slide_summary`。如果发行版尚未包含该字段，可在源码根目录运行 `cargo install --locked --path crates/deckprobe-cli`。

```sh
npm install -g deckprobe
deckprobe targets pptx
deckprobe -t author -o modified_at report.docx
deckprobe --slides 3 --view values deck.pptx
deckprobe --slides 3 -t slide_objects -o slide_summary,slide_count deck.pptx
```

`-t` 指定必查字段。`-o` 只返回已选路径顺带覆盖的字段，不会触发额外探测。最后一条命令扫描第 3 页对象时，也能得到本页统计和文稿总页数。同一张图放置两次算两张，版式和母版中继承的图形不计入本页。

### 文件没有后缀，或者后缀写错了怎么办？

DeckProbe 先读文件头，再检查容器内部的主文档、根对象或数据流。即使把 PPTX 改名为 `renamed.docx`，也能按 PowerPoint 读取页数。Agent 应以 `driver.profile` 选择后续查询。证据相互矛盾且无法消除歧义时，探测会明确报错。

```sh
deckprobe -t slide_count - < deck.pptx
deckprobe -t format_profile,extension_matches,slide_count --view values renamed.docx
```

默认情况下，后缀缺失与不符分别产生 `EXTENSION_MISSING` 和 `EXTENSION_MISMATCH` 提示。用 `-f pptx` 要求内容为 PPTX，用 `--require-extension-match` 要求文件名与内容相符。`--strict` 检查必查字段是否有结果。

在 `deckprobe formats` 或 MCP 的 `list_formats` 中检查 `detection.policy` 是否为 `content_first`。使用本地构建时，可将 `DECKPROBE_MCP_BIN` 设为新二进制文件的绝对路径。

## 性能实测

在一份 100 页的合成演示文稿上，联合查询三层信息与只列出对象使用同一条路径，额外解压量为 **0 字节**。

| 查询 | 中位数 | p95 | 解压字节数 |
| --- | ---: | ---: | ---: |
| 总页数 | 3.335 ms | 4.377 ms | 3,353 |
| 第 50 页统计 | 3.395 ms | 3.780 ms | 18,152 |
| 全部 100 页统计 | 5.188 ms | 5.533 ms | 165,068 |
| 第 50 页对象清单 | 3.457 ms | 3.944 ms | 18,152 |
| 对象清单、本页统计和总页数 | 3.490 ms | 4.568 ms | 18,152 |

在 macOS arm64 上使用 release 构建。每页有 20 个图片元素，不含图片二进制数据。每项预热一次，再启动 30 次独立进程，从启动 CLI 计时到 JSON 解码完成。结果仅代表本机合成样本，未计入安装和 MCP 通信。

```sh
cargo build --locked --release -p deckprobe
python3 scripts/bench_slides.py
```

## 格式与探测范围

| 格式 | 可查询字段数 | 示例 |
| --- | ---: | --- |
| PDF | 35 | 页数、链接、附件、签名 |
| DOCX | 37 | 段落、表格、批注、图形位置 |
| XLSX | 40 | 工作表、可见性、图表、数据透视表 |
| PPTX | 45 | 逐页统计、对象层级、动画 |

这些数值包含各探测级别下可用的共享字段和显式清单。实际文件可能缺少某些信息。也支持旧版 Office 的核心元数据和现代 ZIP/IWA 格式的 Keynote、Numbers、Pages。XLSB 仅支持格式识别。

```sh
deckprobe formats
deckprobe targets pptx | jq '[.targets[] | select(.applicable)] | length'
deckprobe --plan -t @summary deck.pptx
deckprobe -t hidden_slide_count deck.pptx
deckprobe --slides 3 -t slide_motion deck.pptx
```

## 如何判断结果是否可靠

PDF 的加密标记、打开是否需要密码、页树能否读取是三个独立信号。无法确认的页数保持未知。

`deckprobe -t encrypted,password_protected,page_tree_readable,page_count input.pdf`

[四条设计原则](../../../docs/PROBE-DESIGN.md)包括在时间预算内优先保证可靠性、按文件与内容及对象分层查询、复用探测路径、自适应与渐进式探测。需要完整读取 PDF 时，默认元数据预算可从 16 MiB、500 毫秒按需扩展至最多 128 MiB、900 毫秒。手动指定的限制优先。 共享读取不等于执行所有计算。可选字段只复用已有证据，不应单独触发昂贵遍历或第二次解析。

查询范围和资源预算相互独立。读取单页对象可能很快，统计隐藏页数却需要检查每一页。`header`、`metadata` 和 `deep` 控制可用路径和默认预算。可用 `--timeout-ms` 限制探测时间，用 `--telemetry` 查看耗时。

- `exact` 表示直接读取权威结构。`high` 可能来自应用保存的旧统计值。`confidence_score` 是固定分值，不能解释为准确率。
- 遇到 `partial` 时检查 `execution.unresolved_targets`，保留可用结果。`--strict` 在必查字段未满足时返回退出码 `5`。未知数量不可当成零。
- 使用对象清单前检查 `complete` 和 `selection.unavailable`。文档探测不执行宏，也不能证明文件安全。

[JSON Schema](../../../docs/deckprobe-report.schema.json) · [CLI](../../../docs/CLI-REFERENCE.md) · [Benchmark](../../../scripts/bench_slides.py)

## 接入 Agent 和应用

先预览 Agent Skill 的安装位置，或通过 JSONL 批量处理本地文件。

```sh
deckprobe install --skills --dry-run --pretty
deckprobe install --skills
printf '%s\n' '{"path":"report.pdf"}' '{"path":"deck.pptx"}' | deckprobe --jsonl -t @summary
```

使用 MCP 时，将示例目录替换为允许访问的绝对路径。先通过 `list_targets` 发现字段，再调用 `probe` 或 `probe_batch`。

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

用 `npm install deckprobe` 安装 JavaScript SDK。浏览器中可直接通过 WebAssembly 读取本地文件。处理大文件时建议使用 Worker。

[Node.js / WebAssembly](../../../packages/sdk/js/README.md) · [MCP](../../../packages/mcp/README.md) · [安装指南](../../../docs/INSTALLATION.md)

## 开发与贡献

```sh
cargo build --locked -p deckprobe
cargo test --locked --workspace
```

提交问题时请附上版本、命令、预期结果以及去除敏感信息的最小复现样本。安全漏洞请私下报告。

[CONTRIBUTING](../../../CONTRIBUTING.md) · [SECURITY](../../../SECURITY.md) · [CHANGELOG](../../../CHANGELOG.md)

## 开源协议

DeckProbe · [Apache-2.0](../../../LICENSE) · [NOTICE](../../../NOTICE)

MCP Server · [MIT](../../../packages/mcp/LICENSE)

[英文原文与完整技术参考](../../../README.md)
