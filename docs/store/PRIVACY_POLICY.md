# 개인정보 처리방침 (초안)

> 초안이다. 공개 전에 `[ ]` 부분을 채우고, 법적 검토가 필요하면 전문가에게 확인받는다. 이 문서의 내용은 앱 v0.3.0의 실제 동작(알림·마이크 권한만 사용, 네트워크 통신 코드 없음)을 근거로 썼다. **앱에 광고·통계·로그인·인터넷 통신을 넣으면 반드시 이 문서를 먼저 고친다.** (구글 플레이 결제는 `docs/store/BILLING.md` 참고. 아이폰 결제는 아직 없음.)
> 스토어(Google Play, App Store) 등록에는 이 방침을 **누구나 열 수 있는 웹 주소**로 올려야 한다(예: GitHub Pages).

## 사왓디 개인정보 처리방침

시행일: [YYYY-MM-DD]
운영자: [이름 또는 단체명]
문의: [이메일 주소]

### 1. 수집하는 개인정보
사왓디는 **이름, 이메일, 전화번호, 위치, 연락처, 사진, 기기 식별자 등 어떤 개인정보도 수집하지 않습니다.** 회원가입과 로그인이 없습니다.

### 2. 기기에 저장되는 학습 기록
학습 진도(푼 레슨, 오답 노트, 연속 학습일, 선택한 말투와 단계, 화면 설정)는 **사용자의 기기 안, 앱 전용 저장 공간에만** 저장됩니다. 이 정보는 운영자나 제3자에게 전송되지 않습니다. 앱을 삭제하면 함께 지워집니다.

다만 사용자가 휴대폰의 **기기 백업**(안드로이드의 Google 백업, 아이폰의 iCloud 백업)을 켜 두었다면, 운영체제가 이 학습 기록 파일을 사용자 본인의 백업 공간에 함께 보관하고, 새 휴대폰으로 옮기거나 앱을 다시 설치할 때 되돌려 줍니다. 이는 휴대폰의 기능으로, 사왓디 운영자는 그 내용을 받거나 볼 수 없습니다. 안드로이드에서는 학습 기록 파일 하나만 백업 대상으로 정했고, 녹음 등 다른 파일은 포함하지 않습니다. 기기 설정에서 백업을 끌 수 있습니다.

### 3. 외부로 전송되는 정보
사왓디는 학습 중 인터넷에 접속하지 않으며, 광고, 통계 분석, 충돌 보고 도구를 사용하지 않습니다. 사용자의 정보가 외부 서버로 전송되지 않습니다.

### 4. 앱 권한
(학습 기록 백업: 이용자가 '백업 코드 복사'나 '클립보드에서 불러오기' 버튼을 누를 때만 기기 클립보드를 쓰며, 코드는 앱이 어디로도 전송하지 않습니다.)

사왓디는 카메라, 위치, 저장소, 연락처 등의 권한을 요청하지 않습니다. 구글 플레이 버전에서는 단원 3 이후를 여는 **한 번 결제(인앱 구매)**를 구글 플레이 결제로 처리합니다. 결제 정보(카드 등)는 구글이 처리하며 사왓디는 받거나 저장하지 않습니다. 앱은 구글 플레이에 '이 계정이 이 상품을 가졌는지'만 물어 구매를 확인하고, 자체 서버나 로그인은 없습니다. 단, 이용자가 '내 소리 녹음' 버튼을 처음 누를 때 **마이크 권한**을 요청합니다(발음 연습에서 자기 목소리를 원어민 음성과 번갈아 들어 보는 기능). 녹음은 기기 안의 앱 전용 임시 공간에만 저장되고, 다음 녹음으로 덮어쓰거나 레슨을 나갈 때 지워지며, 서버로 전송하거나 분석·채점하지 않습니다. 또한 이용자가 **'매일 학습 알림'을 켰을 때에 한해 알림 권한**을 요청합니다. 알림은 기기 안에서 정해진 시각에 표시되며(서버를 거치지 않음), 설정에서 언제든 끄거나 권한을 거부할 수 있습니다. 알림 설정(켬/끔, 시각)은 학습 기록과 함께 기기 안에만 저장됩니다. 안드로이드에서는 알림 시각에 맞추기 위해 기기 재시작 후 알림 예약을 복원하는 권한(부팅 완료 수신)을 사용합니다.

### 5. 음성
앱에 들어 있는 태국어 음성은 AI 음성 합성으로 만든 것입니다. 사용자의 목소리를 녹음하거나 분석하지 않습니다.

### 6. 아동
사왓디는 개인정보를 수집하지 않으므로 연령과 관계없이 사용할 수 있습니다. 보호자가 아동의 학습 기록을 지우려면 앱을 삭제하면 됩니다.

### 7. 방침의 변경
방침이 바뀌면 앱 안 또는 이 페이지에 새 시행일과 함께 알립니다. 수집하는 정보가 늘어나는 변경은 사전에 알리고 동의를 받습니다.

### 8. 문의
개인정보 관련 문의는 [이메일 주소]로 보내 주세요.

---

# Privacy Policy (draft, English)

Effective date: [YYYY-MM-DD] · Operator: [name] · Contact: [email]

**Sawasdee (사왓디) does not collect any personal information.** There is no sign-up or login, and the app does not request any device permissions (no camera, microphone, location, contacts or storage access).

Your learning progress (finished lessons, mistake notebook, streak, chosen speech style and level, theme) is stored only on your device, in the app's private storage. It is never sent to the operator or to any third party, and it is removed when you uninstall the app.

The app does not connect to the internet while you study, and it uses no ads, analytics or crash-reporting tools. The Thai audio in the app is generated with AI speech synthesis; the app does not record or analyze your voice.

Because no personal data is collected, the app can be used at any age. We will post any change to this policy with a new effective date. Questions: [email].
