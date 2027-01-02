<div align="center">

# DeckProbe

[English](../../../README.md) · [简体中文](../../../docs/i18n/zh-CN/README.md) · [日本語](../../../docs/i18n/ja/README.md) · **한국어**

**문서를 위한 ffprobe.**

PDF, Microsoft Office, Apple iWork 문서를 로컬에서 분석하고 각 결과의 근거를 JSON으로 확인하세요.

[![CI](https://github.com/deckflow/deckprobe/actions/workflows/ci.yml/badge.svg)](https://github.com/deckflow/deckprobe/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-2f80ed.svg)](../../../LICENSE)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg)](https://www.rust-lang.org/)

[CLI](../../../docs/CLI-REFERENCE.md) · [Agent Skills](../../../skills/README.md) · [MCP](../../../packages/mcp/README.md) · [브라우저에서 체험하기](https://deckflow.github.io/deckprobe/) · [Releases](https://github.com/deckflow/deckprobe/releases)

</div>

슬라이드는 모두 몇 장일까요? 세 번째 슬라이드에 그림이 몇 개 있고, 그중 어떤 개체가 같은 이미지를 참조할까요? DeckProbe로 파일 전체부터 슬라이드 내용, 개별 개체까지 필요한 범위만 살펴볼 수 있습니다. Office 실행, 페이지 렌더링, 파일 업로드가 필요 없습니다.

## 빠른 시작

Node.js 20 이상에서 파일 이름을 로컬 파일명으로 바꿔 실행하세요. 처음 실행할 때 패키지와 네이티브 의존성을 다운로드합니다.

```sh
npx -y deckprobe -t page_count report.pdf
npx -y deckprobe -t slide_count -C slide_count=exact deck.pptx
```

두 번째 명령은 프레젠테이션의 슬라이드 목록에서 정확한 장수를 확인합니다. 슬라이드가 두 장인 테스트 파일에서 가져온 결과입니다. `results["powerpoint.slide_count"]`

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

전역 설치 후 `targets pptx`로 현재 버전에서 `slide_summary`를 지원하는지 확인하세요. 배포 버전에 없다면 저장소 루트에서 `cargo install --locked --path crates/deckprobe-cli`를 실행하세요.

```sh
npm install -g deckprobe
deckprobe targets pptx
deckprobe -t author -o modified_at report.docx
deckprobe --slides 3 --view values deck.pptx
deckprobe --slides 3 -t slide_objects -o slide_summary,slide_count deck.pptx
```

`-t`는 필수 항목을 지정합니다. `-o`는 이미 선택된 경로에서 얻을 수 있는 정보만 추가로 반환합니다. 마지막 명령은 세 번째 슬라이드의 개체를 읽으면서 해당 슬라이드 통계와 전체 슬라이드 수도 함께 가져옵니다. 같은 그림을 두 번 배치하면 두 개로 셉니다. 레이아웃이나 마스터에서 상속한 도형은 제외합니다.

### 확장자가 없거나 잘못된 파일

DeckProbe는 파일 헤더를 읽고 컨테이너의 주 문서, 루트 개체 또는 스트림을 확인해 형식을 판별합니다. PPTX 파일의 이름을 `renamed.docx`로 바꿔도 PowerPoint 슬라이드 수를 확인할 수 있습니다. 에이전트는 `driver.profile`을 기준으로 다음 조회 항목을 선택합니다. 내부 정보가 서로 충돌해 형식을 확정할 수 없으면 오류를 반환합니다.

```sh
deckprobe -t slide_count - < deck.pptx
deckprobe -t format_profile,extension_matches,slide_count --view values renamed.docx
```

확장자가 없으면 `EXTENSION_MISSING`, 내용과 다르면 `EXTENSION_MISMATCH`가 기록됩니다. `-f pptx`는 실제 내용이 PPTX인지 확인하고, `--require-extension-match`는 확장자가 내용과 일치하는지 확인합니다. `--strict`는 필수 항목의 결과를 얻었는지 확인합니다.

`deckprobe formats` 또는 MCP의 `list_formats`에서 `detection.policy`가 `content_first`인지 확인하세요. 로컬 빌드를 사용하려면 `DECKPROBE_MCP_BIN`에 실행 파일의 절대 경로를 지정하세요.

## 벤치마크

슬라이드 100장으로 구성한 합성 파일에서 세 가지 정보를 함께 조회해도 개체 목록만 조회할 때와 같은 경로를 사용했습니다. 추가로 압축을 푼 데이터는 **0바이트**였습니다.

| 조회 항목 | 중앙값 | p95 | 압축 해제 바이트 수 |
| --- | ---: | ---: | ---: |
| 전체 슬라이드 수 | 3.335 ms | 4.377 ms | 3,353 |
| 50번째 슬라이드 통계 | 3.395 ms | 3.780 ms | 18,152 |
| 100장 전체 통계 | 5.188 ms | 5.533 ms | 165,068 |
| 50번째 슬라이드 개체 목록 | 3.457 ms | 3.944 ms | 18,152 |
| 개체 목록, 통계, 전체 슬라이드 수 동시 조회 | 3.490 ms | 4.568 ms | 18,152 |

macOS arm64에서 릴리스 빌드로 측정했습니다. 슬라이드마다 그림 요소가 20개씩 있으며 실제 이미지 데이터는 없습니다. 항목별로 한 번 예열한 뒤 새 프로세스를 30회 실행해 CLI 시작부터 JSON 디코딩까지 측정했습니다. 이 환경의 합성 파일에 한정된 수치이며 설치와 MCP 통신 시간은 제외했습니다.

```sh
cargo build --locked --release -p deckprobe
python3 scripts/bench_slides.py
```

## 지원 형식과 분석 범위

| 형식 | 조회 가능 항목 수 | 예시 |
| --- | ---: | --- |
| PDF | 35 | 페이지 수, 링크, 첨부 파일, 서명 |
| DOCX | 37 | 단락, 표, 메모, 그리기 개체 위치 |
| XLSX | 40 | 시트, 표시 상태, 차트, 피벗 테이블 |
| PPTX | 45 | 슬라이드별 통계, 개체 계층, 애니메이션 |

항목 수에는 모든 탐색 단계의 공통 항목과 명시적으로 요청하는 목록이 포함됩니다. 파일에 따라 일부 정보가 없을 수 있습니다. 구형 Office의 기본 메타데이터와 ZIP/IWA 형식의 Keynote, Numbers, Pages도 지원합니다. XLSB는 형식만 식별합니다.

```sh
deckprobe formats
deckprobe targets pptx | jq '[.targets[] | select(.applicable)] | length'
deckprobe --plan -t @summary deck.pptx
deckprobe -t hidden_slide_count deck.pptx
deckprobe --slides 3 -t slide_motion deck.pptx
```

## 결과 해석

PDF 암호화 여부, 열기 암호 필요 여부, 페이지 트리 읽기 가능 여부를 따로 확인할 수 있습니다. 확인할 수 없는 페이지 수는 미상으로 남습니다.

`deckprobe -t encrypted,password_protected,page_tree_readable,page_count input.pdf`

[네 가지 설계 원칙](../../../docs/PROBE-DESIGN.md)은 시간 내 신뢰도 확보, 세 단계의 조회, 읽기 결과 재사용, 점진적 예산 조정입니다. PDF 전체가 필요한 경우 기본 메타데이터 예산을 16 MiB 및 500밀리초에서 최대 128 MiB 및 900밀리초까지 늘립니다. 직접 지정한 한도가 우선합니다. 선택 항목은 기존 근거를 재사용하며 선택 항목만을 위해 비용이 큰 탐색이나 추가 파싱을 실행하지 않습니다.

조회 범위와 리소스 한도는 별개입니다. 한 장의 개체는 빠르게 읽을 수 있지만 숨겨진 슬라이드 수를 확인하려면 모든 슬라이드를 살펴봐야 합니다. `header`, `metadata`, `deep`은 사용할 수 있는 경로와 기본 한도를 정합니다. `--timeout-ms`로 시간을 제한하고 `--telemetry`로 소요 시간을 확인하세요.

- `exact`는 기준이 되는 구조에서 직접 읽은 값입니다. `high`에는 앱이 저장한 오래된 통계가 포함될 수 있습니다. `confidence_score`는 고정 점수이며 정확도를 뜻하지 않습니다.
- `partial`이면 `execution.unresolved_targets`를 확인하고 유효한 결과를 사용하세요. `--strict`는 필수 항목을 얻지 못하면 종료 코드 `5`를 반환합니다. 알 수 없는 개수를 0으로 처리하지 마세요.
- 목록을 사용하기 전에 `complete`와 `selection.unavailable`을 확인하세요. 매크로는 실행하지 않습니다. 분석 결과만으로 파일의 안전성을 보장할 수 없습니다.

[JSON Schema](../../../docs/deckprobe-report.schema.json) · [CLI](../../../docs/CLI-REFERENCE.md) · [Benchmark](../../../scripts/bench_slides.py)

## 에이전트 및 앱 연동

Agent Skill 설치 위치를 미리 확인하거나 JSONL로 여러 로컬 파일을 일괄 처리할 수 있습니다.

```sh
deckprobe install --skills --dry-run --pretty
deckprobe install --skills
printf '%s\n' '{"path":"report.pdf"}' '{"path":"deck.pptx"}' | deckprobe --jsonl -t @summary
```

MCP를 사용할 때는 읽기 권한을 허용할 디렉터리의 절대 경로를 예시 경로 대신 입력하세요. `list_targets`로 항목을 확인한 뒤 `probe` 또는 `probe_batch`를 호출하세요.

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

`npm install deckprobe`로 JavaScript SDK를 설치하세요. 브라우저에서는 WebAssembly로 로컬 파일을 직접 읽을 수 있습니다. 큰 파일은 Worker로 처리하는 것을 권장합니다.

[Node.js / WebAssembly](../../../packages/sdk/js/README.md) · [MCP](../../../packages/mcp/README.md) · [설치 안내](../../../docs/INSTALLATION.md)

## 개발 및 기여

```sh
cargo build --locked -p deckprobe
cargo test --locked --workspace
```

문제를 제보할 때 버전, 명령, 예상 결과와 민감한 정보를 제거한 최소 재현 파일을 첨부해 주세요. 보안 취약점은 비공개로 신고해 주세요.

[CONTRIBUTING](../../../CONTRIBUTING.md) · [SECURITY](../../../SECURITY.md) · [CHANGELOG](../../../CHANGELOG.md)

## 라이선스

DeckProbe · [Apache-2.0](../../../LICENSE) · [NOTICE](../../../NOTICE)

MCP Server · [MIT](../../../packages/mcp/LICENSE)

[영문 원문 및 기술 참고 자료](../../../README.md)
