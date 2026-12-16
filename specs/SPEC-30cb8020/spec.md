<!-- artifact:spec BEGIN -->

# SPEC-30cb8020　認証・アカウント・APIキーと組織の扱い

| 仕様ID | 状態 | 版 | コード基準 | 作成日 |
| --- | --- | --- | --- | --- |
| SPEC-30cb8020 | 下書き（as-is） | 3 | `b2b0dff7` | 2026-12-13 |

## 背景と範囲

一般利用者、管理者、API利用者が現在使える入口と権限の境界を記録する。通常の永続アカウントを対象とし、開発ビルドの試験用ログインを本番の利用手順には含めない。以下のHTML名は /dashboard/ 配下を表す。

## 対象コード

- `llmlb/src/` の [api/router/auth.rs](../../llmlb/src/api/router/auth.rs)、`api/auth.rs`、`api/users.rs`、`api/registration_requests.rs`、`api/api_keys.rs`、`auth/` と対応する `db/` の認証・権限・永続化を扱う。`auth/bootstrap.rs`、`jwt_secret.rs` の初回設定、`api/router/` の認証方式とキー権限の対応を含む。
- `llmlb/src/web/dashboard/src/` の [pages/Login.tsx](../../llmlb/src/web/dashboard/src/pages/Login.tsx) と同じ階層の `Register.tsx`、`ChangePassword.tsx`、`ForgotPassword.tsx`、`ResetPassword.tsx`、管理画面のユーザー・キー操作が対象。現行に組織管理モジュールはない。

ファイル別の対応と他の仕様との重なりは[コード → SPEC 対応表](../README.md#spec-map)を参照。

## ユビキタス言語・主要エンティティ

- 未承認の登録申請と、ログインできるユーザーは別の状態。システムのロールはAdminとViewer。
- JWTはログイン状態、APIキーは権限と任意の有効期限を持つ認証情報。キーには発行者が記録される。
- 組織は過去仕様にある管理単位。評価時点のユーザーとキーに所属組織・組織内ロールはない。

## ユーザーシナリオと受け入れシナリオ

- US-001　利用希望者として登録を申請し、承認後にサインインする。（AC-001、AC-002、AC-003）
- US-002　アカウント所有者としてパスワードを変更または再設定し、サインアウトする。（AC-006、AC-007、AC-008）
- US-003　管理者として申請を審査し、ユーザーと権限を管理する。（AC-004、AC-005、AC-009、AC-012、AC-013、AC-015）
- US-004　API利用者として本人のキーを発行・管理し、許可された範囲で利用する。（AC-010、AC-011、AC-014）

## 機能要件

| ID | 現行の振る舞い | コード上の根拠 |
| --- | --- | --- |
| FR-001 | login.html はUsername・Passwordが必須。送信中の再送を止め、失敗は共通の認証エラー。成功時は変更必須ならChange Password、それ以外はDashboardへ移る。登録・再設定申請の導線がある。 | [Login.tsx L15](../../llmlb/src/web/dashboard/src/pages/Login.tsx#L15-L34)、[Login.tsx L71](../../llmlb/src/web/dashboard/src/pages/Login.tsx#L71-L139)、[auth.rs L168](../../llmlb/src/api/auth.rs#L168-L254) |
| FR-002 | register.html はメール形式のログイン名とパスワード・確認を受け付ける。成功は202 pendingで承認待ち画面に移り、自動ログインしない。登録済み・申請中の重複は競合。未処理申請が100件に達すると新規申請は429。 | [Register.tsx L23](../../llmlb/src/web/dashboard/src/pages/Register.tsx#L23-L105)、[auth.rs L364](../../llmlb/src/api/auth.rs#L364-L398)、[registration_requests.rs L31](../../llmlb/src/db/registration_requests.rs#L31-L66)、[20261014154501_registration_requests.sql L10](../../llmlb/migrations/20261014154501_registration_requests.sql#L10-L17) |
| FR-003 | 申請の承認はAdminまたはViewerを指定してユーザーを作成し201。申請時のパスワードを使い初回変更は不要。却下は204で申請を除去し再申請できる。招待コードは使わない。 | [registration_requests.rs L18](../../llmlb/src/api/registration_requests.rs#L18-L53)、[registration_requests.rs L80](../../llmlb/src/db/registration_requests.rs#L80-L123) |
| FR-004 | ユーザー管理と登録申請の審査は、パスワード変更必須を解消済みのAdminのJWTまたは `users.manage` 権限のキーで行う。直接作成時は生成された初期パスワードを表示して変更を要求。名前・ロール・パスワード・通知用メールを編集できる。最後の管理者は降格・削除できない。 | [auth.rs L30](../../llmlb/src/api/router/auth.rs#L30-L63)、[users.rs L170](../../llmlb/src/api/users.rs#L170-L232)、[users.rs L307](../../llmlb/src/api/users.rs#L307-L317)、[20261014154501_registration_requests.sql L40](../../llmlb/migrations/20261014154501_registration_requests.sql#L40-L53) |
| FR-005 | change-password.html は現パスワードと新パスワード・確認を要求。誤った現パスワードは専用表示。変更必須の間は通常画面へ戻せず、保護対象のAPIは403。成功時にサーバーはCookieを更新し、画面は約1.5秒後にログインへ進む。 | [ChangePassword.tsx L25](../../llmlb/src/web/dashboard/src/pages/ChangePassword.tsx#L25-L82)、[ChangePassword.tsx L166](../../llmlb/src/web/dashboard/src/pages/ChangePassword.tsx#L166-L182)、[auth.rs L416](../../llmlb/src/api/auth.rs#L416-L454)、[auth.rs L467](../../llmlb/src/api/auth.rs#L467-L528)、[middleware.rs L475](../../llmlb/src/auth/middleware.rs#L475-L497) |
| FR-006 | forgot-password.html は通知用メールとは別にログイン名で照合する。応答はアカウントの存在の有無を明かさず、受理は202。画面は管理者からリンクを受け取るよう案内する。該当ユーザーには有効期間30分の再設定情報を発行する。 | [ForgotPassword.tsx L16](../../llmlb/src/web/dashboard/src/pages/ForgotPassword.tsx#L16-L58)、[auth.rs L85](../../llmlb/src/api/auth.rs#L85)、[auth.rs L542](../../llmlb/src/api/auth.rs#L542-L592) |
| FR-007 | reset-password.html はURLフラグメントのトークンを読み取ってURLから取り除き、未指定なら手入力できる。無効・使用済み・期限切れは拒否し再申請へ誘導。成功は204で再ログインを案内する。 | [ResetPassword.tsx L21](../../llmlb/src/web/dashboard/src/pages/ResetPassword.tsx#L21-L123)、[auth.rs L601](../../llmlb/src/api/auth.rs#L601-L664)、[password_reset_tokens.rs L64](../../llmlb/src/db/password_reset_tokens.rs#L64-L78) |
| FR-008 | 本人情報、ログアウト、パスワード変更はJWTで利用。ログアウトはCookieを解除し204。通常のユーザー更新でロールまたはパスワードが変わると失効基準が進み、DB照合に成功すれば旧JWTは拒否される。 | [auth.rs L14](../../llmlb/src/api/router/auth.rs#L14-L24)、[auth.rs L263](../../llmlb/src/api/auth.rs#L263-L271)、[users.rs L269](../../llmlb/src/db/users.rs#L269-L291)、[middleware.rs L376](../../llmlb/src/auth/middleware.rs#L376-L399) |
| FR-009 | 本人用キー一覧・発行・編集・削除は変更必須を解消したJWTで利用。名前と任意の期限を指定でき、平文は新規発行時のみ。発行者単位で一覧・更新・削除する。更新項目は名前と期限。発行時、Viewerは推論（openai.inference）とモデル参照（openai.models.read）に固定、Adminは空でない権限集合を指定する。 | [auth.rs L65](../../llmlb/src/api/router/auth.rs#L65-L85)、[api_keys.rs L108](../../llmlb/src/api/api_keys.rs#L108-L157)、[api_keys.rs L168](../../llmlb/src/api/api_keys.rs#L168-L294)、[useApiKeyModalViewModel.ts L245](../../llmlb/src/web/dashboard/src/viewmodels/useApiKeyModalViewModel.ts#L245-L297)、[auth.rs L64](../../llmlb/src/common/auth.rs#L64-L96) |
| FR-010 | キー認証では保存済みハッシュ、期限、必要な権限を照合する。キー検索のDBエラーは401。JWTとキーを受け付ける管理経路では、JWTを抽出できればその検証を優先する。キーでの認証時に発行者の現ロールを再照合しない。発行者と別の利用帰属先・所属の割当、組織の作成／改名／アーカイブ、組織管理者への委譲はない。 | [auth.rs L10](../../llmlb/src/common/auth.rs#L10-L61)、[middleware.rs L264](../../llmlb/src/auth/middleware.rs#L264-L300)、[middleware.rs L727](../../llmlb/src/auth/middleware.rs#L727-L785)、[auth.rs L30](../../llmlb/src/api/router/auth.rs#L30-L95) |
| FR-011 | 通常ビルドは起動時にusersが0件の場合だけ初回Adminを作成する。管理者用パスワードの環境変数が非空ならその値を使い、未指定・空なら対話入力。いずれも検証とハッシュ化を行い、初回変更は不要。不正値による初期化エラー時は起動を中断。開発ビルドではこの判定前に開発専用アカウントの存在を確認する。 | [初期化](../../llmlb/src/bootstrap.rs#L164-L171)、[件数](../../llmlb/src/db/users.rs#L385-L391)、[環境変数](../../llmlb/src/auth/bootstrap.rs#L25-L46)、[対話](../../llmlb/src/auth/bootstrap.rs#L70-L104)、[順序](../../llmlb/src/auth/bootstrap.rs#L201-L227) |
| FR-012 | 署名秘密は空でない環境変数を優先し、次に既存ファイルを読む。ファイルがないか内容が空なら生成・保存する。書込み後の権限設定はUnixで0600。既存の非空ファイルを読むだけの経路では権限を設定し直さない。 | [優先順](../../llmlb/src/jwt_secret.rs#L37-L78)、[読込みと保存](../../llmlb/src/jwt_secret.rs#L82-L113) |
| FR-013 | 管理APIは経路別にAdminのJWT、一般JWT、指定権限のキーを区別する。キー権限名だけで操作可否を推測できない。モデル登録、配布用一覧、マニフェスト、接続先操作、計測出力で必要な権限が異なる。 | [権限定義](../../llmlb/src/common/auth.rs#L63-L113)、[経路ごとの照合](../../llmlb/src/auth/middleware.rs#L727-L785) |

### 認証・管理APIの入口

特記のないパスは `/api` 配下。JWTは署名・有効期間・失効検査を通過したもの。「変更済み」はパスワード変更必須フラグがないことを表す。以下は認証・認可の入口の条件。Cookieによる更新時のCSRF照合や、対象モデルの存在等の条件は別に適用される。

| 利用条件 | 操作 |
| --- | --- |
| ログイン前でも可 | POST auth/login、auth/register、auth/forgot-password、auth/reset-password |
| JWT、初回変更前でも可 | GET auth/me、POST auth/logout、PUT auth/change-password |
| JWT、変更必須を解消済み | GET・POST me/api-keys、PUT・DELETE me/api-keys/{id} |
| 変更必須を解消済みのAdminのJWTまたは `users.manage` 権限のキー | GET・POST users、PUT・DELETE users/{id}、GET registration-requests、POST registration-requests/{id}/approve、DELETE registration-requests/{id} |
| JWT（Admin／Viewer）または `endpoints.read` のキー | [接続先のGET](../../llmlb/src/api/router/endpoints.rs#L33-L78)。一覧、個別、モデル一覧・情報、ダウンロード進捗、当日・日別・モデル別統計、モデル別TPS |
| AdminのJWTまたは `endpoints.manage` のキー | [接続先の変更](../../llmlb/src/api/router/endpoints.rs#L80-L109)。登録、編集、削除、テスト、同期、ダウンロード、個別モデル削除 |
| 変更済みAdminのJWTまたは `logs.read` のキー | [GET endpoints/{id}/logs](../../llmlb/src/api/router/endpoints.rs#L14-L28)。DashboardのLBログとは別 |
| 変更済みAdminのJWTまたは `models.manage` のキー | [POST models/register、DELETE models/{*model_name}](../../llmlb/src/api/router/models.rs#L15-L32) |
| AdminのJWTまたは `registry.read` のキー | [GET models、models/hub](../../llmlb/src/api/router/models.rs#L53-L69)。同期用一覧と状態付き一覧。この2経路に変更必須の検査はない |
| `registry.read` のキーのみ | [GET models/registry/{model_name}/manifest.json](../../llmlb/src/api/router/models.rs#L37-L51)。AdminのJWT単独では不可 |
| 変更済みAdminのJWTまたは `metrics.read` のキー | [GET metrics/cloud、metrics/cloud/export](../../llmlb/src/api/router/metrics.rs#L11-L29)。Prometheusと日別出力 |
| `openai.models.read` のキーのみ | [GET /v1/models と個別モデル](../../llmlb/src/api/router/inference.rs#L62-L75)。登録・配布用の一覧とは別 |
| `openai.inference` のキーのみ | [公開推論POST](../../llmlb/src/api/router/inference.rs#L16-L61)。MessagesはAPIバージョンの検査もある |

`api_keys.manage` は権限定義にあるが、本人用 `me/api-keys` はJWT専用。混合経路でJWTを抽出できた場合はその判定を優先し、キーの権限と合算しない。Dashboardの履歴・LBログは [SPEC-6d1e2454 FR-017](../SPEC-6d1e2454/spec.md)、監査は [SPEC-f8f85227 FR-004](../SPEC-f8f85227/spec.md) を参照。

## 受け入れ基準

現行の再現条件を示す。チェック欄は実行結果の記入用で、制約・欠陥を将来も維持する合意を意味しない。

- [ ] AC-001 （US-001、FR-001）**Given** ログインフォームで **When** 誤った認証情報を送る。 **Then** 共通の失敗表示になり、Dashboardには進まない。
- [ ] AC-002 （US-001、FR-002、FR-003）**Given** 未登録・未申請で空きがあり **When** 有効な入力で申請する。 **Then** 202で承認待ちになる。承認前にはこの申請でログインできない。
- [ ] AC-003 （US-001、FR-002）**Given** 未処理が100件で **When** 別の新規名で申請する。 **Then** 429が返る。推論の待機者数とは連動しない。
- [ ] AC-004 （US-003、FR-003、FR-004）**Given** 承認可能な申請があり **When** 管理者が付与するロールにViewerを選んで承認する。 **Then** Viewerが作成され申請が消える。直接作成時と異なり申請時のパスワードで通常画面に進む。
- [ ] AC-005 （US-003、FR-004）**Given** Adminが1人だけのとき **When** その人を降格または削除する。 **Then** 処理は失敗し、Adminが残る。
- [ ] AC-006 （US-002、FR-001、FR-005、NFR-001）**Given** 初回変更必須のユーザーで **When** ログインし、正しい現パスワードと有効な新パスワードを指定する。 **Then** 変更画面を経て再ログインに進み、新しいパスワードで通常画面を利用できる。
- [ ] AC-007 （US-002、FR-006、FR-007）**Given** 有効な再設定情報があり **When** 更新を完了して同じ情報を再使用する。 **Then** 最初だけ成功し、再使用は拒否される。
- [ ] AC-008 （US-002、FR-008、NFR-002）**Given** ログイン済みのブラウザで **When** ログアウトする。 **Then** 認証用Cookieが解除され、次の本人確認は認証を要求する。
- [ ] AC-009 （US-003、FR-008、FR-010）**Given** 他にも管理者がいる状態で **When** 管理者をViewerへ変更し、DBが正常な状態で旧JWTを確認する。 **Then** 有効期限前でも旧JWTは401。キーの権限については同じ失効結果を推定しない。
- [ ] AC-010 （US-004、FR-009、FR-010）**Given** Viewerとして本人用キーを作り **When** 一覧を再取得する。 **Then** 固定の2権限を確認でき、平文は再取得できない。別人のキーは含まれない。
- [ ] AC-011 （US-004、FR-010）**Given** 2人がそれぞれキーを持つ状態で **When** 管理画面でアカウント情報を確認する。 **Then** システムロールはあるが組織への割当・組織別利用量の操作はない。
- [ ] AC-012 （US-003、FR-008、NFR-003）**Given** 有効期限内のJWTで失効情報をDB照合できず **When** 失効確認だけの判定結果を確認する。 **Then** この検査では拒否されない。後続の権限・データ取得処理の成功は保証されない。
- [ ] AC-013 （US-003、FR-004、FR-008、NFR-002、NFR-003）**Given** 他に管理者が残り、削除済みの通常アカウントに発行したパスワード変更必須のないAdminのJWTが有効期間内で **When** ユーザー一覧の認可結果と本人情報の照会結果を比べる。 **Then** DB正常時も一覧はJWT内のAdminとして許可され得る。本人情報はユーザー不在となる。現行の欠陥である。
- [ ] AC-014 （US-004、FR-009、FR-010、FR-013）**Given** 同じ配布マニフェストに対し **When** AdminのJWT単独、モデル参照だけのキー、配布用の `registry.read` キーの認可条件を比較する。 **Then** 配布経路の権限を満たすのは最後のキーだけ。公開モデル参照権限とは別である。
- [ ] AC-015 （US-003、FR-011、FR-012）**Given** 通常ビルドで初回ユーザー作成と署名秘密の保存が済み、環境変数の上書きがない状態で **When** 同じDBと保存先で再起動する。 **Then** 初回Adminは増えず、既存の空でない署名秘密が使われる。

## 非機能要件

| ID | 観測できる制約・確認範囲 | 根拠 |
| --- | --- | --- |
| NFR-001 | 新パスワードは8文字以上、UTF-8で72バイト以下、ASCII大文字・数字を各1文字以上。画面の強度表示とサーバー検査は区別する。保存にはbcryptを使う。 | [password.rs L7](../../llmlb/src/auth/password.rs#L7-L18)、[password.rs L49](../../llmlb/src/auth/password.rs#L49-L86)、[PasswordStrengthMeter.tsx L12](../../llmlb/src/web/dashboard/src/components/auth/PasswordStrengthMeter.tsx#L12-L80) |
| NFR-002 | 通常JWTは24時間。JWT CookieはHttpOnly・SameSite=Laxで、Secureは接続条件に依存する。Cookie認証の対象更新ではCSRF照合を行う。 | [jwt.rs L8](../../llmlb/src/auth/jwt.rs#L8-L45)、[cookie.rs L8](../../llmlb/src/auth/cookie.rs#L8-L30)、[middleware.rs L500](../../llmlb/src/auth/middleware.rs#L500-L553) |
| NFR-003 | **認可上の欠陥。** JWTの失効照合でDB参照に失敗した場合も、正常に検索してユーザーが不在の場合も通過する。削除だけでは管理権限が直ちに失効しない。再設定情報がログに残り得る。 | [middleware.rs L367](../../llmlb/src/auth/middleware.rs#L367-L399)、[auth.rs L555](../../llmlb/src/api/auth.rs#L555-L573) |

## 成功基準

- SC-001　未処理・承認・却下・変更必須・通常ログインを区別し、各画面遷移とAPI応答を照合できる。
- SC-002　本人、他の利用者、最後の管理者、失効済みセッションの操作結果を区別できる。

## エッジケースと既存仕様との差異

- **削除と降格の違い（AC-009・013）**　[降格](../../llmlb/src/db/users.rs#L269-L291)では失効基準が進む。[削除](../../llmlb/src/db/users.rs#L344-L375)では比較対象の行が消えるため、[失効検査](../../llmlb/src/auth/middleware.rs#L376-L399)を通過し、[認可層](../../llmlb/src/auth/middleware.rs#L732-L747)と[ユーザー一覧](../../llmlb/src/api/users.rs#L106-L141)がJWT内のロールを採用する。降格後に削除した場合にも、降格前のJWTが再び認可され得る。通常の[有効期限](../../llmlb/src/auth/jwt.rs#L8-L39)は発行から24時間で、削除時から延長されない。[本人照会](../../llmlb/src/api/auth.rs#L328-L335)はユーザー行を必要とする。全APIでの成功やキーの存続を意味しない。キーの[外部キー定義](../../llmlb/migrations/001_init.sql#L24-L31)は発行者削除時に連動削除を指定する。

- [#913](https://github.com/akiojin/llmlb/issues/913) の登録申請・承認制と一致する。申請件数上限と認証失敗は別の結果である。
- [#947](https://github.com/akiojin/llmlb/issues/947#issuecomment-6534004215) の0または1組織への所属、組織内ロール、利用帰属、越境防止とUTC集計は基準版に未反映。[#949](https://github.com/akiojin/llmlb/issues/949) の月間利用上限による受付制御もない。
- **過去仕様との食い違い**　#947 の単一所属（0または1組織）は、[2026-12-13 のオーナー決定](https://github.com/akiojin/llmlb/issues/947#issuecomment-7657176749)により GitHub 式の複数所属へ変更予定。決定内容はリンク先を参照。[将来仕様の対応](../README.md#ten-index)は、`SPEC-TEN-001`（`SPEC-33142d58`）がアカウント・認証・APIキー、`SPEC-TEN-002`（`SPEC-46feb631`）が組織・所属・組織ロールと閲覧範囲。
- **移行元の区別**　基準版のアカウントには組織欄がない。`7950640a` の `llmlb/migrations/20261030050000_organizations.sql` にある単一所属の列は保全版のもの。現行のAdmin／Viewerだけから所属先や組織内ロールは復元できない。
- Claude F-26 のロール変更後の扱いは本書FR-008のとおり。現在の失効基準を取得できる場合とNFR-003の例外を分ける。

## 未決定

> **[統合後の判断](../README.md#observed-questions)**（下記の設問は第3版当時の原文）　Q-06では組織の境界を有効にした後の未帰属キーによる新規推論を禁止する（T-3）。Q-07では最新の認可を確認できない新規要求を実行しない（O-14）。2026-12-16の本人決定（[T-2](../README.md#review-agreements)）で、個人キーは発行者アカウントの無効化で即時停止し、組織共有キーは組織側で一覧・停止する。[TEN-001](../SPEC-33142d58/spec.md)と[TEN-002](../SPEC-46feb631/spec.md)の将来要件。移行手順とQ-08の本人確認手順は別途扱う。

複数所属への変更は決定済み。Q-06 は現行アカウント、未帰属キー、過去の利用記録の移行に関する判断を扱う。

- Q-06　[NEEDS CLARIFICATION: 組織情報を持たない現行アカウントとシステムロール、未帰属キー、過去の利用記録を、誰がいつどの根拠で移行するか。]
- Q-07　[NEEDS CLARIFICATION: 認可情報の取得不能時、新規推論に直前の判定の再利用を認めるか。発行者と利用者が異なるキーは両者のどの権限で制限するか。]
- Q-08　[NEEDS CLARIFICATION: 再設定情報の本人への引渡し、既存ログの保護、管理者の本人確認に何を要求するか。]

## 関連資料

[仕様索引](../README.md) ／ [SPEC-0287c2d1 推論プロキシの受付・転送・再試行](../SPEC-0287c2d1/spec.md) ／ [SPEC-6d1e2454 Dashboard の監視・管理画面](../SPEC-6d1e2454/spec.md) ／ [SPEC-f8f85227 監査ログの記録・検索・検証](../SPEC-f8f85227/spec.md)。両席の評価との対応は B-01、B-03〜B-06／G-01、G-02、G-07、C-05、X-02。

<!-- artifact:spec END -->
