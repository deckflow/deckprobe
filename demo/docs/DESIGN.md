# DeckProbe Browser Demo — Design Spec

## 1. 设计命题

DeckProbe 是 **ffprobe for documents**。页面要读起来像一台仪器的控制台，不是一个营销落地页：用户按 `01 输入 → 02 请求 → 03 结果` 走一遍，拿到一份带来源和置信度的结构化证据。

参考稿：`docs/DeckProbe Browser Inspector.html`。本规范是该稿在真实功能上的落地版本。

## 2. 视觉方向：Dark Inspector

深近黑底 + 一抹石灰绿强调色。所有强调只给一个颜色，其余全部靠灰阶层级拉开。**不用**多彩语义色堆叠、不用紫色渐变、不用玻璃拟物。

### 色板

| Token | Hex | 用途 |
|---|---|---|
| `--bg` | `#0A0E12` | 页背景 |
| `--panel` | `#0E141A` | 面板 |
| `--panel-2` | `#121A21` | 面板内分区 / 输入底 |
| `--panel-3` | `#101820` | 统计格 |
| `--code-bg` | `#0B1116` | 代码块 |
| `--accent` | `#C6F24E` | 唯一强调色 |
| `--accent-ink` | `#0A0E12` | 强调底上的文字 |
| `--text` | `#E8EDF2` | 主文字 |
| `--text-2` / `--text-3` | `#C3CDD6` / `#B8C4CE` | 次级 / 代码文字 |
| `--muted` → `--muted-5` | `#97A3AE` `#8A97A3` `#6B7783` `#5C6874` `#4A555F` | 五级灰阶 |
| `--warn` | `#E8B04B` | estimated / medium 置信度 |
| `--danger` | `#FF8C7A` | 错误 / failed |
| `--line` | `rgba(255,255,255,0.07)` | 主分割线 |

灰阶有五级是刻意的：证据表里 target / value / status / confidence / path 五列必须靠层级区分，不能靠颜色。

### 字体

| 角色 | 字体 | 理由 |
|---|---|---|
| Display / Body | **Archivo** 300–700 | 紧凑几何无衬线，大字号收紧字距后有仪器感 |
| Data | **Spline Sans Mono** 300–500 | 所有 target、路径、字节、JSON |

由 Google Fonts 提供（站点托管在 GitHub Pages）。这是页面上唯一的第三方请求，与文档字节无关。

### 圆角与间距

面板 `16px`，面板内块 `11–13px`，按钮 `10px`，标签 `5–7px`，胶囊 `999px`。横向留白由 `--gut` 统一控制：桌面 `56px`，≤1080px `28px`，≤760px `18px`。

## 3. 信息架构（单页）

```text
┌──────────────────────────────────────────────────────────┐
│ ● DECKPROBE / browser inspector    [● wasm v2.2.0] github │ sticky topbar
├──────────────────────────────────────────────────────────┤
│ FFPROBE FOR DOCUMENTS                                     │
│ Know what a file is          │ Document bytes  never up…  │ hero
│ before you open it.          │ Output contract schema v2  │
│ <lede>                       │ Rendering/OCR   never exec │
├──────────────────────────────────────────────────────────┤
│ 01 Input <file>  │ 02 Request <sel·level> │ 03 Result <s> │ step rail
├────────────────────────────┬─────────────────────────────┤
│ Choose a document  01/INPUT│ Shape the request 02/REQUEST│
│  sample rows               │  execution path (segmented) │
│  ── OR ──                  │  target preset (4 cards)    │
│  drop / browse             │  min confidence · telemetry │
│  selection readout         │  ▸ advanced request         │
│                            │  SDK CALL snippet (live)    │
│                            │  [Preview plan][Run probe]  │
├────────────────────────────┴─────────────────────────────┤
│ <filename>  ok · module worker              03 / RESULT   │
│  ┌ DETECTED FORMAT ┬ RESOLVED ┬ ELAPSED ┬ PHYSICAL READ ┐│
│  │ pptx            │ 17/17    │ 4.3ms   │ 7.1KB         ││
│  ├─ Evidence 17 │ Plan 5 │ Catalog │ JSON 1 ─────────────┤│
│  │ target │ value │ status │ conf. │ evidence path      ││
├──────────────────────────────────────────────────────────┤
│ WHERE IT STOPS — 01/02/03 boundary notes                 │
└──────────────────────────────────────────────────────────┘
```

首屏原则：hero 之后立刻是两块可操作面板。进阶控制（多选 selector、自定义 target、level、budget、piggyback）收在 `▸ Advanced request` 里，不挤占主线。

## 4. 组件规格

### Topbar
Sticky，`backdrop-filter: blur(16px)`。左：石灰绿圆角方块 logo（内嵌一个描边圆点）+ `DECKPROBE` + `/ browser inspector`。右：runtime 胶囊（脉冲圆点 + 标签 + 版本）+ github 幽灵按钮。引擎初始化失败时圆点转 `--danger` 且停止脉冲，标签改 `engine offline`。

### Hero
`78px` 大标题（`clamp` 到移动端 `40px`），字距 `-0.045em`，行高 `0.94`。背景两层装饰：石灰绿径向光晕 + `56px` 网格，网格用 `mask-image` 向下淡出。右侧四行事实表（bytes / 契约 / 不做什么 / 安装命令）。

### Step rail
三段 `01 Input / 02 Request / 03 Result`，每段带一句 mono 状态注解。当前段 `--accent`，已完成段 `--text-2`，未到达段 `--muted-5`。

### Sample rows
`46px` 扩展名徽章 + 文件名 + mono 描述 + 选中勾点。选中态描边 `--accent-line`、底色 `rgba(198,242,78,0.06)`、徽章转石灰绿。**未选中时勾点 `opacity: 0`**，不能常显。

### Preset cards（4 张）
`Document summary` / `Fast identity` / `Security review` / `Deep inspection`，每张三行：标题、mono 的 `selectors · level`、一句描述。卡片是 (selectors + level) 的快捷方式；一旦用户在 Advanced 里改动到不匹配任何一张，**全部熄灭**，不假装仍处于某个预设。

### Segmented / chips / switch
- Execution path：两格 segmented，选中格填充 `--accent`
- 单选组（level、preset cards、thread）：`role="radiogroup"` + roving tabindex + 方向键
- 多选组（selectors）：`aria-pressed` 切换按钮，全部可 Tab
- 状态更新必须**原地改属性**，重建 DOM 会吞掉焦点
- Telemetry：40×22 轨道 + 16px 滑块，选中转 `--accent`

### SDK call snippet
实时反映当前请求的 `ProbeCallOptions`，随任意控件变化重渲染。头部显示实际的 import 说明符（worker 与主线程不同）。这是「所见即所调用」的凭据。

### Result 面板
- 未运行：虚线空态卡
- 运行中：石灰绿描边卡 + 阶段文字（带闪烁光标）+ 进度条 + 扫光
- 错误：`--danger` 描边卡，显示 code / 标题 / message
- 成功：左侧 `62px` 大字 profile（如 `pptx`）+ driver / 文件 / 路由行；右侧三格统计（Resolved、In-browser total、Physical read）
- **同一时刻只允许一块可见**——见 §6

### Tabs
`Evidence / Plan / Catalog / JSON`，各带计数。选中态底部 2px 石灰绿下划线。
- **Evidence**：五列表格 `target | value | status | conf. | evidence path`，附 all/unresolved 过滤器与 diagnostics 列表
- **Plan**：按 `execution.paths` 分组的卡片，列出每条路径产出的 target 与它读取的 source
- **Catalog**：`targets(format)` 目录（不适用项降透明度），折叠区内含 `formats()` 与 `schema()`
- **JSON**：原始 schema-v2 信封 + copy / download

### 动效
`dp-pulse`（runtime 圆点）、`dp-rise`（结果与表行入场）、`dp-sweep`（进度条扫光）、`dp-blink`（光标）。`prefers-reduced-motion: reduce` 时全部关闭，并禁用所有 transition。

真实探测常在 5–120ms 返回，因此运行态设 **620ms 下限**，否则阶段读数只会闪一下。计量表显示的仍是引擎真实 `elapsed_ms`，不受该下限影响。

## 5. 响应式

- ≥1080px：hero 两栏、面板两栏、证据表五列
- ≤1080px：全部塌成单栏，`--gut` 降到 28px
- ≤760px：`--gut` 18px；step rail 竖排；preset 卡与统计格单列；**证据表放弃五列网格**，每行变成堆叠记录（target+status 一行，value / path / conf. 各占整行）

## 6. 实现约束（踩过的坑）

1. **`[hidden]` 必须显式 `display: none !important`**。UA 样式表的 `[hidden]` 优先级低于任何作者 `display` 规则，而 `.report` / `.errorbox` 都是 `display: grid`——不加这条会出现空态、错误框、归零的统计表同时显示。
2. **file input 用 `.sr-only` 而非 `hidden`**。`hidden` 元素不可聚焦，键盘用户将完全无法选文件。
3. **chip 组只改属性不重建**，否则激活后焦点落回 `<body>`。
4. **`elapsed_ms` 必须取整到 0.1ms**，遥测返回的是浮点，直出会得到 `6.1000000000000005 ms`。

## 7. 版本差异记录

- **v1**：深色制图台稿 — 落在「深色 + 等宽数据」常见 AI 默认上，弃用。
- **v2**：浅色 flatbed scanner 隐喻，青色扫描梁，Syne + Source Sans 3 + IBM Plex Mono。
- **v3**：范围扩到完整 SDK 面，补上 source/path/diagnostics/paths。
- **v4（本版）**：按 `DeckProbe Browser Inspector` 参考稿重做为 **dark inspector**——石灰绿单强调色、Archivo + Spline Sans Mono、01/02/03 流程栏、四标签结果面板。功能面不减：v3 的全部能力（多选 selector、自定义 target、planOnly、budget、minimumConfidence、piggyback、formats/targets/schema）都保留，只是重新编排到 preset 卡 + Advanced 折叠区 + Catalog 标签里。
