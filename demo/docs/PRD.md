# DeckProbe Browser Demo — PRD

## 1. 产品定位

| 项 | 内容 |
|---|---|
| 产品 | DeckProbe Browser Demo |
| 一句话 | 在浏览器里本地探测文档结构，不打开、不上传、不渲染。 |
| 受众 | 评估 `deckprobe` 的前端/后端工程师、产品同学 |
| 成功标准 | 用户 30 秒内完成一次真实探测，并理解「结果来自本地 WASM、带证据与置信度」；进阶用户能在页面内摸清 SDK 的完整能力边界 |
| 托管 | GitHub Pages：`https://deckflow.github.io/deckprobe/`（由 `deckflow/deckprobe` 仓库部署） |
| 非目标 | 不替代 CLI；不做批量评测台；不做方法论展示；不上传任何文档 |

## 2. 问题与价值

用户第一次接触 DeckProbe 时，最难相信的是三件事：

1. 浏览器里真的能解析 PDF / Office / iWork；
2. 文件不会被上传；
3. 「证据」不是营销词——每条结论都能指到它的来源。

Demo 的工作是用一次交互把前两点证明清楚，再用可选的深入路径把第三点摊开。

## 3. 范围

### 必须有（P0）

- 拖拽或选择本地文档（单文件）
- 一键载入内置合成样本文档（无需用户自带文件）
- 探测意图：preset **多选**（可组合）+ 自定义 target 输入
- 探测深度（level）与执行线程（Worker / 主线程）
- 展示 schema-v2 探测结果：状态、驱动、费用计数、逐 target 证据
- 每条证据展示 **value / confidence / source / path**
- 展示 `diagnostics` 与 `execution.unresolved_targets`（解释 partial 从何而来）
- 展示 `execution.paths`（规划器实际选择的读取路径）
- 可展开查看原始 JSON
- 明确文案：字节不离开当前标签页
- 响应式：桌面优先，手机可用
- 无后端、纯静态部署

### 应该有（P1）

- 进阶选项：`planOnly`、`minimumConfidence`、`allowPiggyback`、`budget` 四项上限
- 能力发现面板：`formats()` / `targets(format)` / `schema()`

### 不做（Out of scope）

- 多文件批量、历史记录、账号体系
- **私有 fixture 语料**一键加载（内置样本必须是脚本合成、不含任何真实文档内容）
- 性能基准对比表 / 方法论说明
- 服务端代理或文件暂存
- 深色模式切换（首版固定一版视觉）

## 4. 用户流程

```text
进入页面
  → 看到品牌主张 + 隐私承诺 + 空扫描台
  → 拖入/选择一份文档，或点内置样本
  →（可选）调整 targets / level / 执行线程 /（进阶）预算与置信度
  → 点击 Probe
  → 扫描过程反馈
  → 证据读出区展示结果（含来源、诊断、读取路径）
  →（可选）展开原始 JSON / 查看引擎能力 / 换文件重探
```

## 5. 功能规格

### 5.1 输入

| 字段 | 规则 |
|---|---|
| 输入类型 | `File`（浏览器文件选择、拖放，或内置样本 fetch 后包成 `File`） |
| 数量 | 单文件；新文件覆盖旧文件 |
| 支持扩展名 | `.pdf` `.docx` `.docm` `.dotx` `.dotm` `.xlsx` `.xlsm` `.xltx` `.xltm` `.xlsb` `.pptx` `.pptm` `.ppsx` `.ppsm` `.potx` `.potm` `.doc` `.xls` `.ppt` `.key` `.numbers` `.pages` |
| 非法输入 | 无扩展名或**空文件（0 字节）**时，状态区给出可操作提示，不发起探测 |
| `accept` | file input 声明支持的扩展名，收窄系统文件对话框 |

### 5.2 内置样本

`public/samples/` 下 4 份由 `scripts/make-samples.mjs` 合成的文档（pptx / docx / xlsx / pdf）。生成脚本产物确定（固定时间戳、stored ZIP），已提交入库，CI 不运行该脚本。样本内容全部虚构，不触碰 `tests/fixtures/local` 私有语料。

样本经 fetch 后转成 `File` 交给同一条探测路径——与用户自带文件零差异。

### 5.3 探测控制

| 控制项 | 选项 | 默认 | 交互 |
|---|---|---|---|
| Targets | `@summary` `@default` `@security` `@structure` `@assets` `@quality` `@format` `@header` `@all` | `@summary` | **多选**，至少保留一项 |
| 自定义 target | 任意 target id（如 `powerpoint.slide_count`） | 空 | 文本输入，回车追加为可删除标签 |
| Level | `header` `metadata` `deep` | `metadata` | 单选 |
| Execution | Worker / Main thread | Worker | 单选 |
| Min confidence | `none` `low` `medium` `high` `exact` | `none` | 单选（进阶） |
| Plan only | 开 / 关 | 关 | 进阶；只出计划不执行非 header 探测 |
| Piggyback | 开 / 关 | 开 | 进阶 |
| Budget | 物理字节 / 展开字节 / 归档条目 / 超时 ms | 空=引擎默认 | 进阶；留空即不传 |

每次探测传 `telemetry: true`，以便展示 `elapsed_ms`。

### 5.4 结果呈现

成功 / 部分成功（`ok` / `partial`）：

- 文件名、driver、profile、probe level、engine version
- 费用：file size、bytes read、expanded、random reads、elapsed（**取整到 0.1ms，不得直出浮点尾数**）
- Evidence 列表：target · value/status · source · path · confidence（可视化刻度）
- Diagnostics：level + code + message
- Unresolved targets 与 execution paths
- Raw JSON 折叠区

失败（`error` 报告或 Promise reject）：

- 显示错误码与消息；不假装成功

### 5.5 能力发现面板

折叠区，默认收起，三个视图：

- **Formats**：`formats()` → driver / profiles / support
- **Targets**：`targets(format)` → id、scope、min level、cost class、`applicable`、`supported_levels`
- **Schema**：`schema()` → 原始 JSON

### 5.6 隐私与状态文案

- 常驻：`bytes stay in this tab`（页面语言：英文，与主仓库一致）
- 探测中：busy 状态，禁止重复提交，**清空上一次结果**避免陈旧读数被误读
- 空态：说明证据区用途，引导用户上传或点样本

## 6. 技术约束

| 项 | 选择 |
|---|---|
| 包 | `deckprobe@2.9.1` |
| 构建 | Vite + TypeScript |
| 部署 base | `/deckprobe/` |
| Worker | 使用 SDK 官方 `createDeckProbeWorker()`；保留 module worker URL |
| 依赖 | 无 UI 框架；无后端 |
| 字体 | Google Fonts（Syne / Source Sans 3 / IBM Plex Mono）；站点托管于 GitHub Pages |
| 浏览器 | 现代 Chromium / Safari / Firefox（ES2022 + WASM） |

## 7. 验收标准

1. 冷启动后引擎版本号可见（WASM 初始化成功）。
2. 拖入一份 `.pdf` / `.pptx` / `.docx` 任一，点击 Probe，1–3 秒内出现证据列表。
3. 点击任一内置样本可直接完成一次探测，无需用户自带文件。
4. 切换到 Main thread 再探测，结果结构一致。
5. 多选两个以上 preset 或追加自定义 target 后，证据条目相应增加。
6. Network 面板无文档内容上传请求（仅字体/自身静态资源/样本下载）。
7. `npm ci && npm run build` 通过；Pages 部署后子路径资源不 404。
8. 键盘可达：**文件选择**、chip、进阶选项、按钮、raw JSON 展开均可 Tab 到达并有可见焦点；单选 chip 组支持方向键；**激活 chip 后焦点不丢失**。
9. `prefers-reduced-motion: reduce` 时扫描动画关闭。
10. 空文件（0 字节）被拒绝并给出提示。
11. `elapsed` 显示不出现 `6.1000000000000005` 这类浮点尾数。

## 8. 里程碑

| 阶段 | 交付 |
|---|---|
| M1 | PRD + 设计规范定稿 |
| M2 | 页面按设计实现并通过本地验收 |
| M3 | 从 npm 安装锁定版本的 `deckprobe`，使用内置 WASM 模块和 Worker |
| M4 | 合入 `deckflow/deckprobe` 的 `demo/`，由主仓工作流发布到 GitHub Pages |
