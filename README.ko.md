<div align="center">

# MinoMeter

**Claude Code와 Codex 사용량이 얼마나 남았는지 한눈에 보고, 클릭 한 번으로 계정을 바꿉니다.**

[MinoDeck](https://minodeck.com)이 만든 무료 macOS 메뉴 막대 앱입니다. 로그인 정보를 다루는 핵심 코드(코어)는 오픈소스로 공개합니다.

[![macOS 12+](https://img.shields.io/badge/macOS-12%2B-000?style=flat-square&logo=apple)](https://minodeck.com/minometer)
[![앱: 무료](https://img.shields.io/badge/app-free-2ea44f?style=flat-square)](https://minodeck.com/minometer)
[![코어: Apache-2.0](https://img.shields.io/badge/core-Apache--2.0-blue?style=flat-square)](LICENSE)

[**내려받기**](https://minodeck.com/minometer) · [기능](#기능) · [이 저장소에 있는 것](#이-저장소에-있는-것과-없는-것) · [로그인 정보 처리 방식](#코어가-로그인-정보를-다루는-방식) · [자주 묻는 질문](#자주-묻는-질문) · [English](README.md)

</div>

[![13초로 보는 MinoMeter: 회사 계정의 주간 한도가 차서 알림이 오고, 클릭 한 번으로 개인 계정으로 바뀌는 모습. minodeck.com에서 영상 보기](docs/images/video.ko.jpg)](https://minodeck.com/minometer)

**비공식 앱입니다.** MinoMeter는 Anthropic, OpenAI와 관계가 없습니다. 사용량은 공식 문서에 없는 엔드포인트에서
읽어 오므로, 제공사가 엔드포인트를 바꾸면 한동안 동작하지 않을 수 있습니다.

## 내려받기

**[minodeck.com/minometer에서 받기](https://minodeck.com/minometer)** (macOS 12 이상, Apple 실리콘과 Intel 모두 지원)

1. 디스크 이미지를 열어 MinoMeter를 응용 프로그램 폴더로 끌어다 놓고 실행합니다. 메뉴 막대에 게이지가 나타납니다.
2. Claude Code나 Codex에 평소처럼 로그인합니다. "저장 안 된 로그인"으로 표시되면 **저장**을 누릅니다.
3. 쓰는 계정마다 같은 과정을 반복합니다. 예를 들면 `work`와 `personal`입니다.

배포 파일은 Developer ID 인증서로 서명하고 Apple 공증을 받았습니다. 내려받은 파일은 직접 확인할 수 있습니다.

```bash
# 디스크 이미지와, 응용 프로그램 폴더에 넣은 앱에 대한 Gatekeeper 판정
spctl -a -t open --context context:primary-signature -v ~/Downloads/MinoMeter.dmg
spctl -a -vv /Applications/MinoMeter.app

# 체크섬: 같은 릴리스의 SHA256SUMS를 같은 폴더에 내려받은 뒤 실행
cd ~/Downloads && shasum -a 256 -c SHA256SUMS --ignore-missing
```

두 `spctl` 명령 모두 `accepted`와 `source=Notarized Developer ID`가 나오면 정상입니다. `SHA256SUMS`는
[minodeck.com/updates/minometer/SHA256SUMS](https://minodeck.com/updates/minometer/SHA256SUMS)에 있고, 디스크 이미지와 업데이트
파일, VS Code 확장의 체크섬이 들어 있습니다.

**VS Code 확장(선택).**
[`MinoMeter-vscode.vsix`](https://minodeck.com/updates/minometer/MinoMeter-vscode.vsix)를 내려받아
`code --install-extension MinoMeter-vscode.vsix`를 실행합니다. 앱이 설치되어 있어야 합니다.

**업데이트.** MinoMeter는 하루에 한 번 minodeck.com을 확인하고, 새 버전이 있으면 "업데이트 설치" 버튼을
보여 줍니다. 버튼을 누르기 전에는 아무것도 설치하지 않으며, MinoMeter 업데이트 키로 서명한 파일만 받아들입니다.
설정에서 확인을 끌 수 있습니다.

## 기능

<img src="docs/images/switch.ko.gif" width="360" alt="회사 계정에서 개인 계정으로 전환하는 모습">

| | |
|---|---|
| **사용량 한눈에 보기** | 저장한 모든 계정의 주간 한도와 모델별 주간 한도를 초기화 시각과 함께 보여 줍니다. 제공사가 5시간 한도를 알려 주면 그것도 표시합니다. |
| **클릭 한 번으로 전환** | 다시 로그인하지 않고 저장해 둔 다른 계정으로 바꿉니다. 열려 있는 Claude Code 세션도 따라 바뀝니다. |
| **플로팅 위젯** | 선택 기능입니다. 사용 중인 계정과 가장 많이 찬 한도를 화면에 띄워 둡니다. |
| **전역 단축키** | 어디서든 ⌃⌘M으로 상태 창을 열고 닫습니다. |
| **한도 알림** | 한도의 80%와 95%에 이르면 알림을 보냅니다. |
| **VS Code 상태 표시줄** | 선택 확장이며 릴리스마다 함께 올라갑니다. 사용 중인 계정의 사용량을 상태 표시줄에 보여 주고, 목록에서 골라 계정을 바꿉니다. |
| **가벼움** | CPU 코어 하나의 1%도 쓰지 않습니다. |
| **개인정보** | 분석 도구가 없습니다. 저장한 로그인 정보는 macOS 키체인에만 있고, 로그인 정보는 해당 제공사에만 보냅니다. |

이미지 속 계정은 예시입니다. 이미지는 화면을 캡처한 것이 아니라 앱의 UI 코드로 그린 것입니다.

## 이 저장소에 있는 것과 없는 것

**MinoMeter의 코어는 오픈소스입니다. 앱 전체는 무료이지만 오픈소스는 아닙니다.**

| 구성 | 내용 | 위치 | 조건 |
|---|---|---|---|
| **코어** | 로그인 정보를 읽고, 계정을 저장·전환하고, 제공사에 사용량을 조회하는 Rust 라이브러리 | 이 저장소의 [`crates/core`](crates/core) | [Apache-2.0](LICENSE) |
| **앱 셸** | 메뉴 막대 아이콘, 상태 창, 위젯, 알림, 업데이터, VS Code 확장, 빌드·배포 도구 | 공개하지 않음 | 무료로 사용 가능, 오픈소스 아님 |

이렇게 나눈 이유는 간단합니다. MinoMeter에서 로그인 정보를 만지거나 제공사와 통신하는 부분은 코어뿐입니다.
그래서 로그인 정보가 어떻게 처리되는지 저희 말만 믿지 않고 직접 읽어 볼 수 있도록 코어를 공개합니다.
코어를 감싼 셸은 코어가 돌려준 값을 화면에 그리고 코어에 전환을 요청할 뿐, 로그인 정보를 직접 읽는 코드가 없습니다.

내려받는 앱은 이 코어에 셸을 더해 빌드한 것입니다.

## 코어가 로그인 정보를 다루는 방식

*사용 중인 로그인*은 명령줄 도구가 직접 읽는 로그인을 말합니다. MinoMeter는 저장한 계정마다 로그인 사본을 하나씩
보관하고, 전환할 때 그 사본 하나를 사용 중인 로그인 자리에 넣습니다.

**로그인 정보가 있는 곳**

| 항목 | 위치 | 코드 |
|---|---|---|
| Claude Code의 사용 중인 로그인 | 키체인 항목 `Claude Code-credentials`, 그리고 `~/.claude.json`에 캐시된 계정 정보(`oauthAccount`) | [`claude.rs`](crates/core/src/claude.rs) |
| Codex의 사용 중인 로그인 | `~/.codex/auth.json` (ChatGPT 계정 로그인만 해당하며, API 키 로그인은 표시하거나 저장하지 않고, 전환할 때 덮어쓰지도 않습니다) | [`codex.rs`](crates/core/src/codex.rs) |
| 저장한 사본 | 계정마다 키체인 항목 하나, 서비스 이름은 `MinoMeter` | [`store.rs`](crates/core/src/store.rs), [`secret.rs`](crates/core/src/secret.rs) |
| 저장한 계정 목록 | `~/.minometer/accounts.json`. ID, 제공사, 이름, 이메일, 요금제만 있고 토큰은 없습니다. 이 폴더는 본인 계정만 읽을 수 있습니다. | [`store.rs`](crates/core/src/store.rs) |

**전환할 때 일어나는 일** ([`lib.rs`](crates/core/src/lib.rs)의 `Manager::switch`)

1. Claude Code의 경우, Claude Code가 로그인을 갱신하는 동안 잡는 잠금(`~/.claude/.oauth_refresh.lock`)을 먼저
   잡습니다. 갱신 도중인 세션이 없도록 하기 위해서입니다. Claude Code가 3초 넘게 잠금을 쥐고 있으면 아무것도
   바꾸지 않고 전환을 멈춥니다.
2. 사용 중인 로그인을 읽어 저장된 어느 계정의 것인지 확인합니다. 아직 저장하지 않은 로그인이면 전환을 거부합니다.
   덮어쓰면 그 로그인이 사라지기 때문입니다.
3. 사용 중인 로그인을 다시 저장합니다. 명령줄 도구는 실행 중에 토큰을 갱신하므로, 전에 저장한 사본은 이미
   낡았을 수 있습니다.
4. 고른 계정의 저장된 로그인을 사용 중인 로그인 자리에 씁니다. Claude Code는 키체인 항목과 `~/.claude.json`의
   `oauthAccount` 항목을 바꾸고(Claude Code가 쓰는 것과 같은 `~/.claude.json.lock` 잠금을 잡은 상태에서),
   Codex는 `~/.codex/auth.json`을 한 번에 교체합니다(본인 계정만 읽을 수 있는 권한).

**통신하는 호스트**

| 호스트 | 요청 | 시점 | 보내는 것 | 코드 |
|---|---|---|---|---|
| `api.anthropic.com` | `GET /api/oauth/usage` | Claude 계정의 사용량을 조회할 때 | 해당 계정의 액세스 토큰 | [`claude.rs`](crates/core/src/claude.rs) |
| `api.anthropic.com` | `GET /api/oauth/profile` | Claude 로그인이 어느 계정의 것인지 확인할 때. 저장할 때, 그리고 사용 중인 로그인이 저장된 사본과 일치하지 않을 때입니다. | 해당 로그인의 액세스 토큰 | [`claude.rs`](crates/core/src/claude.rs) |
| `platform.claude.com` | `POST /v1/oauth/token` | 사용 중이 아닌 저장된 Claude 로그인이 만료됐을 때, 사용량을 계속 조회할 수 있도록 갱신 | 해당 로그인의 리프레시 토큰과 Claude Code의 공개 클라이언트 ID | [`claude.rs`](crates/core/src/claude.rs) |
| `chatgpt.com` | `GET /backend-api/wham/usage` | Codex 계정의 사용량을 조회할 때 | 해당 계정의 액세스 토큰과 계정 ID | [`codex.rs`](crates/core/src/codex.rs) |

이것이 전부입니다. 모든 요청은 [`util.rs`](crates/core/src/util.rs)의 함수 두 개를 거치며,
`grep -rn "https://" crates/core/src`를 실행하면 코드에 있는 주소가 모두 나옵니다. 그중 두 개는 요청 주소가
아닙니다. `https://api.openai.com/auth`는 Codex 로그인 안에 있는 필드 이름이고, `https://example.test`는
테스트에 쓰는 주소입니다.

알아 두면 좋은 점:

- **사용 중인 로그인은 MinoMeter가 갱신하지 않습니다.** 갱신은 명령줄 도구가 직접 합니다. 어떤 도구도 쓰고 있지
  않은 저장된 사본만 갱신하고, 갱신한 사본은 곧바로 다시 저장합니다.
- **Codex 로그인이 누구의 것인지는 네트워크 없이 확인합니다.** 로그인에 들어 있는 ID 토큰에서 읽습니다. 코어는
  저장된 Codex 로그인을 갱신하지 않으며, 만료된 경우 그 계정으로 한 번 전환해 달라고 안내합니다.
- **키체인은 macOS 기본 도구인 `/usr/bin/security`로 읽고 씁니다** ([`secret.rs`](crates/core/src/secret.rs)).
  로그인 정보는 다른 프로그램이 볼 수 없는 표준 입력으로 넘깁니다. 다만 약 2KB가 넘는 로그인은 이 방식으로
  넘길 수 없어(Codex 로그인이 그 정도 길이입니다), 도구가 실행되는 순간에만 인자로 전달합니다.
- **요청마다 자신을 밝힙니다.** `User-Agent`는 `MinoMeter/<버전>`과 제품 페이지 주소입니다
  ([`util.rs`](crates/core/src/util.rs)). 코어는 다른 프로그램의 이름으로 요청하지 않습니다.
- **조회 간격을 둡니다** ([`lib.rs`](crates/core/src/lib.rs)). 사용 중인 계정은 100초에 한 번, 나머지 계정은
  10분에 한 번까지만 조회하고, 제공사가 "요청이 너무 많다"고 답하면 15분 동안 쉽니다.
- 앱 셸은 여기에 연결 하나를 더합니다. 업데이트가 있는지 확인하려고 `minodeck.com`에 접속합니다.

## 코어 빌드와 테스트

macOS와 Rust(stable, [rustup](https://rustup.rs)으로 설치)가 필요합니다.

```bash
git clone https://github.com/minodeck/minometer.git
cd minometer
cargo test
```

테스트는 가짜 명령줄 도구와 메모리 안의 비밀 저장소를 상대로 돌기 때문에, 실제 로그인 정보를 읽지 않고
네트워크도 쓰지 않습니다. 테스트 하나는 로그인 키체인에 `MinoMeter-test`라는 항목을 썼다가 지우는데,
`cargo test -- --ignored`로 직접 요청할 때만 실행됩니다.

라이브러리는 `Manager`에서 시작합니다.

```rust
let manager = minometer_core::Manager::new()?;
let snapshot = manager.snapshot(false); // 사용 중인 로그인을 읽고 사용량을 조회합니다
for a in &snapshot.accounts {
    println!("{} ({}): {} limits, active: {}", a.account.label, a.account.provider, a.windows.len(), a.active);
}
if let Some(first) = snapshot.accounts.first() {
    manager.switch(&first.account.id)?; // 이 계정을 사용 중인 로그인으로 만듭니다
}
```

| 파일 | 내용 |
|---|---|
| [`lib.rs`](crates/core/src/lib.rs) | `Manager`: 현황 조회, 저장, 전환, 이름 변경, 삭제, 조회 간격 조절 |
| [`claude.rs`](crates/core/src/claude.rs) | Claude Code: 키체인 항목, `~/.claude.json`, 사용량·프로필·갱신 요청 |
| [`codex.rs`](crates/core/src/codex.rs) | Codex: `~/.codex/auth.json`, 사용량 요청 |
| [`secret.rs`](crates/core/src/secret.rs) | 키체인 항목 읽기와 쓰기 |
| [`store.rs`](crates/core/src/store.rs) | 저장한 계정: 목록 파일, 계정별 키체인 항목 |
| [`lock.rs`](crates/core/src/lock.rs) | Claude Code도 쓰는 디렉터리 잠금 |
| [`util.rs`](crates/core/src/util.rs) | HTTP 요청, 토큰 내용 읽기, 시각 변환 |

## 자주 묻는 질문

**공식 도구인가요?** 아닙니다. MinoMeter는 비공식 앱이며 Anthropic, OpenAI와 관계가 없습니다.

**앱 전체가 오픈소스인가요?** 아닙니다. 이 저장소의 코어는 Apache-2.0으로 공개한 오픈소스입니다. 앱 전체는 무료로
내려받아 쓸 수 있지만, 코어를 감싼 셸은 공개하지 않습니다.

**로그인 정보는 어디에 저장되나요?** 사용자의 Mac에만 저장됩니다. MinoMeter는 Claude Code나 Codex가 이미 저장해 둔
로그인의 사본을 보관했다가 전환할 때 되돌려 놓습니다. 사본은 macOS 키체인에 있고, 사용 중인 로그인은 각 도구가
두는 자리(Claude Code는 키체인, Codex는 `~/.codex/auth.json`)에 그대로 있습니다. 로그인 정보는 해당 제공사에만
보내며, 사용 데이터는 수집하지 않습니다.

**어떤 한도를 보여 주나요?** 주간 한도와 모델별 주간 한도를 보여 줍니다. 제공사가 5시간 한도를 알려 주면 그것도
표시합니다.

**숫자가 바로 바뀌지 않을 때가 있어요.** 제공사는 너무 잦은 조회를 잠시 막습니다. MinoMeter는 사용 중인 계정을
2분마다, 나머지 계정을 10분마다 조회합니다. 조회가 막히면 마지막 값을 "N분 전 값"으로 표시해 두고 15분 안에
다시 시도합니다.

**Windows에서도 되나요?** 지금은 macOS 전용입니다. Windows 버전은 수요가 있으면 검토하겠습니다. 필요하시면
[이슈](https://github.com/minodeck/minometer/issues)로 알려 주세요.

**버그를 발견했어요.** [이슈](https://github.com/minodeck/minometer/issues)를 열어 주세요. 로그는
`~/.minometer/minometer.log`에 있습니다. 로그인 정보는 들어 있지 않지만 계정 이름은 들어 있으니 첨부하기 전에
확인해 주세요.

**보안 문제를 발견했어요.** 공개 이슈 대신 비공개로 알려 주세요. [SECURITY.md](SECURITY.md)를 참고하시면 됩니다.

## MinoDeck의 다른 앱

| | |
|---|---|
| **[MinoTabs](https://minodeck.com/minotabs)** | Mac용입니다. Option+Tab을 누르면 Chrome 탭이 격자 화면으로 한눈에 보입니다. 다른 앱에서는 같은 키로 그 앱의 창 목록이 나옵니다. 화면 공유로 접속했을 때 특히 편합니다. |
| **[MinoFind](https://minodeck.com/minofind)** | 기기 안에서 검색하는 2단 파일 관리자입니다. 지금은 Mac에서 쓸 수 있고, Windows 버전도 준비하고 있습니다. |

## 라이선스, 고지, 상표

- **라이선스.** 이 저장소의 모든 내용은 [Apache License 2.0](LICENSE)을 따릅니다. 라이선스 조건 안에서 상업적
  용도를 포함해 자유롭게 사용, 수정, 재배포할 수 있습니다.
- **고지.** 이 코드나 이를 바탕으로 만든 결과물을 배포할 때는 MinoDeck을 밝힌 [NOTICE](NOTICE) 파일을 함께
  두어야 합니다. 라이선스가 요구하는 조건입니다.
- **상표.** "MinoMeter"와 "MinoDeck"이라는 이름, 그리고 앱 아이콘은 MinoDeck의 상표이며 라이선스 대상이 아닙니다.
  "MinoMeter core by MinoDeck 기반"이라고 밝히는 것은 괜찮지만, 배포하는 빌드나 포크에는 다른 이름과 아이콘을
  써야 합니다. 자세한 내용은 [TRADEMARKS.md](TRADEMARKS.md)에 있습니다.
- **앱.** MinoMeter 앱은 무료로 쓸 수 있습니다. 이 저장소 밖에 있는 부분은 오픈소스가 아닙니다.

Copyright 2026 MinoDeck.
