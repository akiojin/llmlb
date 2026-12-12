<!-- artifact:spec BEGIN -->

# SPEC-6d1e2454　Dashboard の監視・管理画面

| 仕様ID | 状態 | 版 | コード基準 | 作成日 |
| --- | --- | --- | --- | --- |
| SPEC-6d1e2454 | 下書き（as-is） | 2 | `b2b0dff7` | 2026-12-13 |

## 背景と範囲

サインイン後に運用者が見る /dashboard/ の実画面を記録する。タブとダイアログも画面単位で扱う。docs/gui-refresh の統合モックは対象外。認証5画面、Playgroundの2画面、Audit Logの詳細は末尾の関連仕様に分けた。

## 対象コード

- `llmlb/src/web/dashboard/src/` の [App.tsx](../../llmlb/src/web/dashboard/src/App.tsx)、[pages/Dashboard.tsx](../../llmlb/src/web/dashboard/src/pages/Dashboard.tsx)、`components/dashboard/`、`components/users/`、`components/api-keys/`、`components/notifications/` と関連する `hooks/`、`viewmodels/`、`lib/api/` を扱う。
- `llmlb/src/api/` の `router/dashboard.rs`、`dashboard/`、`dashboard_ws.rs`、`endpoints.rs`、`logs.rs`、`system.rs` 等は画面から観測できる範囲。通知の配信処理や更新ファイルの差し替え手順は範囲外。

ファイル別の対応と他の仕様との重なりは[コード → SPEC 対応表](../README.md#spec-map)を参照。

## ユビキタス言語・主要エンティティ

- 概要はロール共通の稼働サマリー。タブはAdminが切り替える詳細領域。初期表示のタブ指定とハッシュによる別画面への遷移は独立する。
- Endpointは推論サーバーの登録単位。モデルが一覧に載ること、Onlineの提供先があること、Readyであることは別々に扱う。

## ユーザーシナリオと受け入れシナリオ

- US-001　利用者として、自分に見える稼働状況とモデルを確認し、キーや表示を管理する。（AC-001、AC-002、AC-003、AC-011）
- US-002　管理者として、接続先とモデルを登録し、提供可否や障害を調べる。（AC-004、AC-005、AC-012）
- US-003　運用者として、利用推移、要求と応答、接続元、ログをたどる。（AC-006、AC-007、AC-008）
- US-004　管理者として、利用者・通知・本体更新の設定を変更する。（AC-009、AC-010）

## 機能要件

| ID | 現行の振る舞い | コード上の根拠 |
| --- | --- | --- |
| FR-001 | 認証確認中はLoading。未認証時はlogin.html、変更必須時はchange-password.htmlへ遷移。#audit-log、#playground/接続先ID、#lb-playground を解釈し、未知のハッシュはDashboard。別画面からの戻る操作でハッシュを消す。 | [App.tsx L14](../../llmlb/src/web/dashboard/src/App.tsx#L14-L96)、[useAuth.tsx L22](../../llmlb/src/web/dashboard/src/hooks/useAuth.tsx#L22-L63) |
| FR-002 | 概要取得失敗時はTry againで再試行する画面に置き換える。成功時は稼働数、待機、現在と5秒平均のreq/s、当日件数、出力TPS、Online比、成功率、トークン、GPU・モデル、要確認事項を表示する。失敗・Offline・待機は要確認件数に加算される。 活動取得の失敗はstale、WebSocketの状態はlive／pollingで区別する。 | [Dashboard.tsx L432](../../llmlb/src/web/dashboard/src/pages/Dashboard.tsx#L432-L499)、[OperationsOverview.tsx L63](../../llmlb/src/web/dashboard/src/components/dashboard/OperationsOverview.tsx#L63-L136)、[useDashboardViewModel.ts L44](../../llmlb/src/web/dashboard/src/viewmodels/useDashboardViewModel.ts#L44-L54) |
| FR-003 | Viewerは概要と簡易Modelsを表示。Adminには更新バナーと6タブがある。?tab= は初期選択に使い、既定はEndpoints。タブ切替のたびにURLを同期するわけではない。 | [Dashboard.tsx L474](../../llmlb/src/web/dashboard/src/pages/Dashboard.tsx#L474-L566)、[useDashboardViewModel.ts L32](../../llmlb/src/web/dashboard/src/viewmodels/useDashboardViewModel.ts#L32-L54) |
| FR-004 | ヘッダーから再読込、テーマ、API Keys、LB Playground、パスワード変更、サインアウトを使える。Adminにはユーザー管理・申請件数、通知、監査の入口もある。テーマは保存値を優先し初回はOS設定を参照する。 | [Header.tsx L133](../../llmlb/src/web/dashboard/src/components/dashboard/Header.tsx#L133-L227)、[Header.tsx L257](../../llmlb/src/web/dashboard/src/components/dashboard/Header.tsx#L257-L325)、[useTheme.ts L14](../../llmlb/src/web/dashboard/src/hooks/useTheme.ts#L14-L34) |
| FR-005 | Endpointsは名前・URL検索、状態と種別の絞り込み、並べ替えに対応。初期はError、Offline、Pending、Onlineの順で10件単位。成功率・遅延・最終確認・活動を表示。失敗率5%以上は警告、20%以上はエラー。 | [EndpointTable.tsx L175](../../llmlb/src/web/dashboard/src/components/dashboard/EndpointTable.tsx#L175-L289)、[EndpointTable.tsx L340](../../llmlb/src/web/dashboard/src/components/dashboard/EndpointTable.tsx#L340-L424)、[useEndpointTableViewModel.ts L12](../../llmlb/src/web/dashboard/src/viewmodels/useEndpointTableViewModel.ts#L12-L21)、[useEndpointTableViewModel.ts L162](../../llmlb/src/web/dashboard/src/viewmodels/useEndpointTableViewModel.ts#L162-L288) |
| FR-006 | 接続先の登録には名前とURLが必要。任意のキー、メモを入力し、種別を自動検出する。接続テスト、Online時のモデル同期、確認後の削除ができる。 | [EndpointTable.tsx L476](../../llmlb/src/web/dashboard/src/components/dashboard/EndpointTable.tsx#L476-L572)、[useEndpointTableViewModel.ts L180](../../llmlb/src/web/dashboard/src/viewmodels/useEndpointTableViewModel.ts#L180-L231)、[endpoints.rs L519](../../llmlb/src/api/endpoints.rs#L519-L606) |
| FR-007 | 詳細の状態は一覧で選択した時点の値を使う。詳細では7／30／90日の日次値、モデル別コンテキスト・TPS・件数・成功率等を確認。表示名・メモ・監視間隔・推論タイムアウトを編集。OnlineならEndpoint Playground、OnlineのxLLMなら個別ダウンロードも使える。 | [EndpointDetailModal.tsx L169](../../llmlb/src/web/dashboard/src/components/dashboard/EndpointDetailModal.tsx#L169-L370)、[useEndpointDetailViewModel.ts L204](../../llmlb/src/web/dashboard/src/viewmodels/useEndpointDetailViewModel.ts#L204-L235)、[useModelDownloadDialogViewModel.ts L57](../../llmlb/src/web/dashboard/src/viewmodels/useModelDownloadDialogViewModel.ts#L57-L111)、[選択](../../llmlb/src/web/dashboard/src/components/dashboard/EndpointTable.tsx#L387-L393)、[詳細に渡す値](../../llmlb/src/web/dashboard/src/components/dashboard/EndpointTable.tsx#L467-L474)、[詳細の状態](../../llmlb/src/web/dashboard/src/viewmodels/useEndpointDetailViewModel.ts#L102-L109) |
| FR-008 | Modelsの既定はCanonical。Detailとの切替、ID検索、再取得に対応。ViewerはID・状態・説明に限定。Adminは状態、複数APIのAND条件、列、並べ替えを選び、展開して接続先別統計とTPSを確認する。統計だけ残るモデルは提供先0、未準備。Readyの行からLB Playgroundを開く。 | [ModelsTable.tsx L248](../../llmlb/src/web/dashboard/src/components/dashboard/ModelsTable.tsx#L248-L325)、[ModelsTable.tsx L437](../../llmlb/src/web/dashboard/src/components/dashboard/ModelsTable.tsx#L437-L529)、[ModelsTable.tsx L560](../../llmlb/src/web/dashboard/src/components/dashboard/ModelsTable.tsx#L560-L694)、[ModelsTable.tsx L755](../../llmlb/src/web/dashboard/src/components/dashboard/ModelsTable.tsx#L755-L805)、[useModelsTableViewModel.ts L291](../../llmlb/src/web/dashboard/src/viewmodels/useModelsTableViewModel.ts#L291-L333) |
| FR-009 | モデル追加は2文字以上で候補を検索し、詳細から複数の対応先へ順にダウンロードを依頼する。送信成功と配備完了を区別する。一覧からのモデル削除は対応するxLLM・Ollamaで確認後に行う。 | [useModelAddWizardViewModel.ts L63](../../llmlb/src/web/dashboard/src/viewmodels/useModelAddWizardViewModel.ts#L63-L90)、[useModelAddWizardViewModel.ts L130](../../llmlb/src/web/dashboard/src/viewmodels/useModelAddWizardViewModel.ts#L130-L186)、[useModelsTableViewModel.ts L380](../../llmlb/src/web/dashboard/src/viewmodels/useModelsTableViewModel.ts#L380-L386) |
| FR-010 | Usageは直近7日と6か月の入力・出力トークンと件数を表示。Requestsは取得した最大100件内で成否を絞り、25／50／100件で表示。選択した行の概要、要求、応答を確認しJSONをコピーできる。 | [useTokenStatsViewModel.ts L41](../../llmlb/src/web/dashboard/src/viewmodels/useTokenStatsViewModel.ts#L41-L63)、[useDashboardDataViewModel.ts L76](../../llmlb/src/web/dashboard/src/viewmodels/useDashboardDataViewModel.ts#L76-L82)、[RequestHistoryTable.tsx L56](../../llmlb/src/web/dashboard/src/components/dashboard/RequestHistoryTable.tsx#L56-L79)、[RequestHistoryTable.tsx L194](../../llmlb/src/web/dashboard/src/components/dashboard/RequestHistoryTable.tsx#L194-L265)、[RequestHistoryTable.tsx L311](../../llmlb/src/web/dashboard/src/components/dashboard/RequestHistoryTable.tsx#L311-L448) |
| FR-011 | TrafficはIPランキングを20件単位、棒グラフをページ先頭10件で表示。24時間のユニークIP、モデル分布、ヒートマップ、IP別の要求・時間帯・モデル・キー別件数へ進める。ip指定はランキングとヒートマップに適用。時間当たりの警告閾値は正の整数を保存する。 | [ClientsTab.tsx L28](../../llmlb/src/web/dashboard/src/components/dashboard/ClientsTab.tsx#L28-L124)、[ClientBarChart.tsx L16](../../llmlb/src/web/dashboard/src/components/dashboard/ClientBarChart.tsx#L16)、[ClientDrilldown.tsx L33](../../llmlb/src/web/dashboard/src/components/dashboard/ClientDrilldown.tsx#L33-L157)、[useClientsTabViewModel.ts L28](../../llmlb/src/web/dashboard/src/viewmodels/useClientsTabViewModel.ts#L28-L57)、[useAlertThresholdSettingsViewModel.ts L36](../../llmlb/src/web/dashboard/src/viewmodels/useAlertThresholdSettingsViewModel.ts#L36-L55) |
| FR-012 | SystemはLBログをレベルで絞り、再取得、自動追尾、表示内容のテキスト出力ができる。Clearはサーバー側の処理という案内だけを表示し、ログは消さない。 | [useLogViewerViewModel.ts L30](../../llmlb/src/web/dashboard/src/viewmodels/useLogViewerViewModel.ts#L30-L78) |
| FR-013 | API Keysは名前・任意期限を指定。Viewerは2権限固定、Adminは10種から1つ以上を選ぶ。発行直後の平文をコピーでき、閉じるか手動更新すると消える。一覧で接頭辞・期限・権限を確認し、削除は確認を求める。 | [useApiKeyModalViewModel.ts L61](../../llmlb/src/web/dashboard/src/viewmodels/useApiKeyModalViewModel.ts#L61-L129)、[useApiKeyModalViewModel.ts L169](../../llmlb/src/web/dashboard/src/viewmodels/useApiKeyModalViewModel.ts#L169-L191)、[useApiKeyModalViewModel.ts L245](../../llmlb/src/web/dashboard/src/viewmodels/useApiKeyModalViewModel.ts#L245-L297) |
| FR-014 | Manage Usersでは申請をViewer（既定）かAdminで承認、または確認後に却下する。直接作成時の初期パスワードは一度表示。利用者の編集、削除と最後の管理者の保護がある。 | [UserModal.tsx L242](../../llmlb/src/web/dashboard/src/components/users/UserModal.tsx#L242-L298)、[UserModal.tsx L309](../../llmlb/src/web/dashboard/src/components/users/UserModal.tsx#L309-L475) |
| FR-015 | 通知では有効化、日次時刻（サーバー現地時刻）、日英、SMTPホスト・ポート（1〜65535）・送信元を扱う。宛先は通知メール設定済みの管理者。状態・理由・直近の送信結果を確認できる。変更があり時刻とポートが有効な場合に保存する。 | [NotificationSettingsModal.tsx L30](../../llmlb/src/web/dashboard/src/components/notifications/NotificationSettingsModal.tsx#L30-L33)、[NotificationSettingsModal.tsx L91](../../llmlb/src/web/dashboard/src/components/notifications/NotificationSettingsModal.tsx#L91-L276) |
| FR-016 | Settingsは更新バナーから開く。Authは認証必須の説明、Scheduleは即時／アイドル時／日時指定と予約取消、Historyは更新履歴。準備済みの強制更新と復元可能な版への切戻しに確認がある。独立したSettingsページはない。 | [Dashboard.tsx L147](../../llmlb/src/web/dashboard/src/pages/Dashboard.tsx#L147-L277)、[Dashboard.tsx L287](../../llmlb/src/web/dashboard/src/pages/Dashboard.tsx#L287-L420)、[useSystemUpdateViewModel.ts L289](../../llmlb/src/web/dashboard/src/viewmodels/useSystemUpdateViewModel.ts#L289-L388) |

### タブの初期指定

| 表示名 | tab の値 | 主な対象 |
| --- | --- | --- |
| Endpoints | endpoints | 接続先・疎通・保守 |
| Models | models | モデルと提供先 |
| Usage | statistics | 日次と月次の集計 |
| Requests | history | 個別の要求と応答 |
| Traffic | clients | 接続元IPと閾値 |
| System | logs | LBログ |

## 受け入れ基準

現行の再現条件を示す。チェック欄は実行結果の記入用で、制約・欠陥を将来も維持する合意を意味しない。

- [ ] AC-001 （US-001、FR-001、FR-002）**Given** 認証済みで未知のハッシュから **When** 概要を取得して失敗する。 **Then** DashboardでTry againが示され、再取得できる。
- [ ] AC-002 （US-001、FR-003、FR-004、FR-008）**Given** Viewerが **When** ?tab=historyで開く。 **Then** 概要と簡易Modelsを表示し、管理タブと管理メニューは出ない。
- [ ] AC-003 （US-001、FR-004、FR-013）**Given** 本人用キーを発行し **When** 平文を表示した後でモーダルを閉じ、再度開く。 **Then** キーのメタデータは残り、平文の再表示はできない。
- [ ] AC-004 （US-002、FR-005、FR-006、FR-007）**Given** Offlineの接続先の詳細で同期とPlaygroundが無効のとき **When** 詳細を閉じ、一覧でOnlineへの更新を確認して開き直す。 **Then** 両操作が有効になる。
- [ ] AC-005 （US-002、FR-008、FR-009）**Given** 提供先のない統計だけのモデルとReadyのモデルがあり **When** 両方の行を見る。 **Then** 前者は未準備、後者からLB Playgroundに進める。追加依頼の受付だけではReadyを保証しない。
- [ ] AC-006 （US-003、FR-003、FR-010）**Given** AdminがUsageからRequestsへ移り **When** 非成功の絞り込みで行を開く。 **Then** 日次・月次の集計とは別に取得範囲内の個別記録を確認できる。
- [ ] AC-007 （US-003、FR-011）**Given** Adminが監査画面でIPを選び **When** ?tab=clients&ip=…で開く。 **Then** Trafficに遷移しランキングとヒートマップに対象IPの条件が入る。
- [ ] AC-008 （US-003、FR-012、NFR-002）**Given** ログがある状態で **When** Clearを押す。 **Then** 説明が出るだけで削除要求は送られない。
- [ ] AC-009 （US-004、FR-014、FR-015）**Given** 管理者が登録申請を承認し **When** 通知用メール未設定のユーザーを確認する。 **Then** 承認で利用者は作成されるが、メール未設定のままでは通知の宛先には含まれない。
- [ ] AC-010 （US-004、FR-016、NFR-003）**Given** Adminが更新バナーから **When** Settingsを開く。 **Then** Auth、Schedule、Historyを確認でき、組織・キューの編集欄はない。
- [ ] AC-011 （US-001、FR-002、FR-003、NFR-001）**Given** Viewerの通常表示で **When** 概要、活動、当日件数の取得設定を確認する。 **Then** WebSocketなしでそれぞれ5秒、1秒、5秒周期の再取得が設定される。
- [ ] AC-012 （US-002、FR-009、NFR-002）**Given** モデル追加の検索欄で **When** 2文字以上を入力して300ミリ秒待つ。 **Then** 候補の検索を最大20件で要求する。

## 非機能要件

| ID | 観測できる制約・確認範囲 | 根拠 |
| --- | --- | --- |
| NFR-001 | 通常のポーリング設定は概要がWebSocket接続時10秒・他5秒、活動が1秒、当日UTC件数が5秒。ViewerはWebSocketを使わない。受信時刻の保証ではない。 | [useDashboardViewModel.ts L32](../../llmlb/src/web/dashboard/src/viewmodels/useDashboardViewModel.ts#L32-L95)、[useDashboardDataViewModel.ts L41](../../llmlb/src/web/dashboard/src/viewmodels/useDashboardDataViewModel.ts#L41-L90) |
| NFR-002 | LBログの取得は200件、更新は5秒。モデル検索は300ミリ秒後に最大20件。個別のダウンロード進捗は2秒間隔。 | [useLogViewerViewModel.ts L30](../../llmlb/src/web/dashboard/src/viewmodels/useLogViewerViewModel.ts#L30-L78)、[useModelAddWizardViewModel.ts L63](../../llmlb/src/web/dashboard/src/viewmodels/useModelAddWizardViewModel.ts#L63-L90)、[useModelDownloadDialogViewModel.ts L57](../../llmlb/src/web/dashboard/src/viewmodels/useModelDownloadDialogViewModel.ts#L57-L111) |
| NFR-003 | 更新確認は30秒の間隔制限がある。適用確認待ちが最長5分に達すると注意表示。成功とは扱わない。 | [useSystemUpdateViewModel.ts L8](../../llmlb/src/web/dashboard/src/viewmodels/useSystemUpdateViewModel.ts#L8-L9)、[useSystemUpdateViewModel.ts L129](../../llmlb/src/web/dashboard/src/viewmodels/useSystemUpdateViewModel.ts#L129-L198)、[useSystemUpdateViewModel.ts L207](../../llmlb/src/web/dashboard/src/viewmodels/useSystemUpdateViewModel.ts#L207-L249) |

## 成功基準

- SC-001　Adminの6タブとViewerの簡易表示を同じURLで照合できる。
- SC-002　画面の非表示、操作の受付、サーバーでの完了を別々に確認できる。

## エッジケースと既存仕様との差異

- [#947](https://github.com/akiojin/llmlb/issues/947#issuecomment-6534004215)・[#1005](https://github.com/akiojin/llmlb/issues/1005#issuecomment-7354990181)・[#1011](https://github.com/akiojin/llmlb/issues/1011) にある組織管理、組織別の統計やキュー編集はない。過去のGUI提案は現行のナビゲーションを表さない。
- ViewerにRequestsやSystemが出なくても、[履歴とログ](../../llmlb/src/api/router/dashboard.rs#L33-L69)には[一般のJWT経路](../../llmlb/src/api/router/dashboard.rs#L187-L199)がある。UI上の非表示だけではAPIの拒否を意味しない。
- 接続先の詳細編集欄では監視間隔5〜3600秒、推論タイムアウト10〜600秒が示される。監視間隔は[作成API](../../llmlb/src/api/endpoints.rs#L553-L559)で10〜300秒の検査があり、実際の巡回は全体設定。RequestsのTokens列は[一覧用変換](../../llmlb/src/web/dashboard/src/viewmodels/useDashboardViewModel.ts#L81-L95)で値が渡らず、未表示になる。

## 未決定

- Q-09　[NEEDS CLARIFICATION: Viewerに許す履歴・ログ・統計の閲覧範囲と本文へのアクセスをどう定めるか。]
- Q-10　[NEEDS CLARIFICATION: ノード別の監視間隔は画面、登録時の検査、実際の全体巡回のどれを基準に統一するか。]

## 関連資料

[仕様索引・未決定一覧](../README.md) ／ [SPEC-93f145d3 エンドポイント選択・キュー・配分制御](../SPEC-93f145d3/spec.md) ／ [SPEC-30cb8020 認証・アカウント・APIキーと組織の扱い](../SPEC-30cb8020/spec.md) ／ [SPEC-f9a001de Endpoint／Load Balancer Playground](../SPEC-f9a001de/spec.md) ／ [SPEC-f8f85227 監査ログの記録・検索・検証](../SPEC-f8f85227/spec.md)。両席の評価との対応は B-03、B-10、B-17、B-21、B-22／G-01、G-14、G-15。

<!-- artifact:spec END -->
