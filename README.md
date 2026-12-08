# 사왓디 (Sawasdee) — 한국인을 위한 태국어

태국 글자 읽기부터 여행·생활 회화까지, 한국어 설명으로 배우는 태국어 학습 앱입니다. Rust + egui로 만들었고 안드로이드(APK)·아이폰·데스크톱에서 같은 코드로 돌아갑니다.

> **시험 단계입니다.** 음성은 AI 합성(Google Cloud Chirp 3 HD)이고, 단어·문장·한글 발음·성조는 태국어 원어민의 검수를 아직 받지 않았습니다. 틀린 곳을 발견하면 이슈로 알려 주세요.

## 안드로이드 시험 설치
[릴리스 페이지](https://github.com/chrisguy7707-ui/sawasdee/releases/latest)에서 `Sawasdee.apk`를 내려받아 설치하세요(안드로이드 8.0 이상, "출처 불명 앱 설치" 허용 필요). 자세한 시험 안내와 설문은 [docs/BETA.md](docs/BETA.md), 바뀐 점은 [docs/CHANGELOG.md](docs/CHANGELOG.md).

## 들어 있는 것 (0.5.1)
- 35개 단원, 단어 525개, 문장 701개, 단원마다 실전 대화 장면(대화 장면 43개), 음성 1,879개
- 듣기 훈련: 성조 듣기, 가격, 시간, 요일·날짜·전화번호, 헷갈리는 말
- 오늘 할 일, 단어·문장 간격 반복 복습, 오답 노트, 받아쓰기, 실력 테스트, 여행 회화집
- 알파벳 탭: 자음 44자·모음·받침·성조 규칙·읽기 퀴즈
- 녹음해서 원어민과 음높이 곡선 비교, 학습 알림, 안드로이드 홈 화면 위젯, 학습 기록 백업
- 광고·로그인 없음, 학습 기록은 기기 안에만 저장. 구글 플레이판은 단원 1~2 무료 + 한 번 결제(`docs/store/BILLING.md`)

## 빌드
| 대상 | 방법 |
|---|---|
| 데스크톱 | `cargo run` |
| 안드로이드 | `sh tools/build_android.sh` (APK와 AAB 생성, 결제 잠금이 있는 플레이판은 `sh tools/build_android.sh play`, 서명 키는 직접 준비: [docs/SIGNING.md](docs/SIGNING.md)) |
| 아이폰 | [ios/README.md](ios/README.md) (Xcode, 실기기는 애플 개발자 서명 필요) |

검사: `cargo build && ./target/debug/sawasdee --selftest`, `python3 tools/check_tones.py`(성조·발음 규칙 검증)

## 문서
[약점 보완 계획](docs/IMPROVEMENT_PLAN.md) · [커리큘럼](docs/CURRICULUM.md) · [개인정보 처리방침 초안](docs/store/PRIVACY_POLICY.md) · [출시 체크리스트](docs/store/LAUNCH_CHECKLIST.md) · [오픈소스 라이선스 고지](assets/legal/licenses.txt)

## 라이선스
아직 정하지 않았습니다. 정해지기 전까지 코드와 콘텐츠의 모든 권리는 저작자에게 있습니다.
