<!-- artifact:spec BEGIN -->

# SPEC-6d1e2454　Dashboard の監視・管理画面

| 仕様ID | 状態 | 版 | コード基準 | 作成日 |
| --- | --- | --- | --- | --- |
| SPEC-6d1e2454 | 下書き（as-is） | 3 | `b2b0dff7` | 2026-12-13 |

## 背景と範囲

サインイン後に運用者が見る /dashboard/ の実画面を記録する。タブとダイアログも画面単位で扱う。docs/gui-refresh の統合モックは対象外。認証5画面、Playgroundの2画面、Audit Logの詳細は末尾の関連仕様に分けた。

## 対象コード

- `llmlb/src/web/dashboard/src/` の [App.tsx](../../llmlb/src/web/dashboard/src/App.tsx)、[pages/Dashboard.tsx](../../llmlb/src/web/dashboard/src/pages/Dashboard.tsx)、`components/dashboard/`、`components/users/`、`components/api-keys/`、`components/notifications/` と関連する `hooks/`、`viewmodels/`、`lib/api/` を扱う。
- `llmlb/src/api/` の `router/dashboard.rs`、`dashboard/`、`dashboard_ws.rs`、`endpoints.rs`、`logs.rs`、`system.rs` を扱う。画面外で取得できる履歴の範囲と、管理画面の設定が作用する `llmlb/src/notifications/`、`llmlb/src/update/` の配信・更新・復旧条件を含む。

ファイル別の対応と他の仕様との重なりは[コード → SPEC 対応表](../README.md#spec-map)を参照。

## ユビキタス言語・主要エンティティ

- 概要はロール共通の稼働サマリー。タブはAdminが切り替える詳細領域。初期表示のタブ指定とハッシュによる別画面への遷移は独立する。
- Endpointは推論サーバーの登録単位。モデルが一覧に載ること、Onlineの提供先があること、Readyであることは別々に扱う。

## ユーザーシナリオと受け入れシナリオ

- US-001　利用者として、自分に見える稼働状況とモデルを確認し、キーや表示を管理する。（AC-001、AC-002、AC-003、AC-011、AC-013）
- US-002　管理者として、接続先とモデルを登録し、提供可否や障害を調べる。（AC-004、AC-005、AC-012）
- US-003　運用者として、利用推移、要求と応答、接続元、ログをたどる。（AC-006、AC-007、AC-008）
- US-004　管理者として、利用者・通知・本体更新の設定を変更する。（AC-009、AC-010、AC-014、AC-015、AC-016）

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
| FR-017 | RequestsとSystemが非表示のViewerでも、変更必須を解消したJWTなら要求・応答履歴とLBログを取得できる。保存された他者の本文を含み得る。表示制御とAPI認可が一致しない現行の欠陥。 | [画面](../../llmlb/src/web/dashboard/src/pages/Dashboard.tsx#L485-L525)、[経路](../../llmlb/src/api/router/dashboard.rs#L33-L69)、[一般JWT](../../llmlb/src/api/router/dashboard.rs#L187-L199)、[履歴の型](../../llmlb/src/common/protocol.rs#L63-L103) |
| FR-018 | 配信を有効にし送信条件を満たすと、日次報告、Offlineへの遷移、登録申請をメールで通知する。日次と障害通知は再送・重複抑止の条件が異なる。登録申請はメール送信の完了を待たない。 | [日次](../../llmlb/src/notifications/daily_digest.rs#L89-L167)、[遷移](../../llmlb/src/notifications/offline_alert.rs#L76-L105)、[申請](../../llmlb/src/notifications/registration.rs#L12-L57)、[申請受付](../../llmlb/src/api/auth.rs#L387-L397) |
| FR-019 | 起動後の自動確認と管理者の手動確認がある。取得可能な新版の準備と適用は別段階。適用は通常と強制で再確認・実行中の処理の待ち方が異なる。 | [自動](../../llmlb/src/update/manager.rs#L533-L611)、[手動](../../llmlb/src/api/system.rs#L90-L129)、[適用](../../llmlb/src/update/apply.rs#L127-L225) |
| FR-020 | ポータブル版は別プロセスで置換、再起動、HTTP応答確認を行う。確認失敗時の自動復旧、手動切戻し、OS別インストーラーは別経路。 | [Windows](../../llmlb/src/update/helper.rs#L60-L93)、[その他の置換](../../llmlb/src/update/helper.rs#L239-L331)、[切戻し](../../llmlb/src/update/manager.rs#L458-L492) |

### タブの初期指定

| 表示名 | tab の値 | 主な対象 |
| --- | --- | --- |
| Endpoints | endpoints | 接続先・疎通・保守 |
| Models | models | モデルと提供先 |
| Usage | statistics | 日次と月次の集計 |
| Requests | history | 個別の要求と応答 |
| Traffic | clients | 接続元IPと閾値 |
| System | logs | LBログ |

### 画面とAPIの閲覧範囲（FR-017）

変更必須を解消したViewerのJWTを前提とする。パスは `/api/dashboard/` 配下。HTTP操作の監査ログは[別のAdmin専用経路](../../llmlb/src/api/router/dashboard.rs#L200-L211)である。

| GETの対象 | 取得できる情報 | 根拠 |
| --- | --- | --- |
| `request-responses` と個別詳細 | 一覧の各行も詳細も保存済みの要求本文と、存在すれば応答本文を持つ。検索条件にログイン本人への限定はない。保存前に置換された値は復元されない。 | [条件](../../llmlb/src/api/dashboard/request_history.rs#L84-L91)、[一覧・詳細](../../llmlb/src/api/dashboard/request_history.rs#L149-L201)、[一覧の型](../../llmlb/src/db/request_history.rs#L737-L740) |
| `request-responses/export` | JSON指定では各レコードを出力。既定のCSVにはモデル、IP、時間、成否等があるが要求・応答本文の列はない。 | [既定](../../llmlb/src/api/dashboard/request_history.rs#L95-L104)、[JSON](../../llmlb/src/api/dashboard/request_history.rs#L218-L264)、[CSV](../../llmlb/src/api/dashboard/request_history.rs#L295-L309) |
| `request-history`、`logs/lb` | 前者は時系列の集計。後者はLBログの行とファイルのパス。要求・応答の保存レコードとは別。 | [時系列](../../llmlb/src/api/dashboard.rs#L303-L307)、[LBログ](../../llmlb/src/api/logs.rs#L52-L62) |
| `clients/{ip}/api-keys`、`settings/{key}` | 接続元別のキーID・名称・件数、予約された通知設定を除く設定値を取得できる。キー平文は含まない。設定変更はAdmin検査がある。 | [経路](../../llmlb/src/api/router/dashboard.rs#L94-L106)、[キー別](../../llmlb/src/db/request_history/clients.rs#L512-L555)、[設定](../../llmlb/src/api/dashboard/settings.rs#L48-L98) |

### 通知の実行条件（FR-018）

| 処理 | 現行の観測範囲 | 根拠 |
| --- | --- | --- |
| 日次報告 | サーバーの現地日付と送信済み日を照合し、当日送信済みなら翌日に進む。状態を読めなければ送らない。送信失敗後は15分以上待って再試行する。送信済み日の保存に失敗すると、再起動後に重複する場合がある。 | [時刻](../../llmlb/src/notifications/schedule.rs#L25-L38)、[間隔](../../llmlb/src/notifications/daily_digest.rs#L23-L28)、[送信](../../llmlb/src/notifications/daily_digest.rs#L91-L157)、[送信済み日](../../llmlb/src/notifications/daily_digest.rs#L203-L215) |
| 障害通知 | Offlineに変わった際に成功した通知だけを重複抑止の対象にする。Offline以外への遷移と登録削除で解除し、イベントの取りこぼしを検知した場合は抑止状態をクリアする。 | [イベント](../../llmlb/src/notifications/offline_alert.rs#L76-L126) |
| 本文 | 日次・障害は接続先名、URL、最終確認、最終エラー等を含み得る。URLの埋込み認証情報を取り除く処理がある。登録申請の通知には申請名が入る。全ての機密文字列の除去は保証されない。 | [項目](../../llmlb/src/notifications/digest.rs#L12-L37)、[本文](../../llmlb/src/notifications/template.rs#L91-L167)、[除去対象](../../llmlb/src/notifications/template.rs#L273-L275)、[登録](../../llmlb/src/notifications/registration.rs#L25-L44) |
| 送信 | 宛先がなければ送信文を作成できない。プレーンテキストのメールを作り、465番では暗黙TLS、それ以外ではSTARTTLSを使う。 | [型](../../llmlb/src/notifications/mailer.rs#L13-L43)、[ポート](../../llmlb/src/notifications/config.rs#L52)、[SMTP](../../llmlb/src/notifications/smtp.rs#L38-L87) |

### 自己更新の実行条件（FR-019・020）

| 工程 | 現行の観測範囲 | 根拠 |
| --- | --- | --- |
| 確認と通知 | 起動時と毎時に確認処理を起動する。既定24時間のキャッシュがあり、毎回配布元にアクセスするとは限らない。Windows・macOSではトレイにも新版、準備完了、失敗等を通知する。 | [定数](../../llmlb/src/update/manager.rs#L25-L35)、[確認](../../llmlb/src/update/check.rs#L115-L158)、[キャッシュ](../../llmlb/src/update/cache.rs#L14-L40)、[通知](../../llmlb/src/update/notifier.rs#L10-L22)、[トレイ](../../llmlb/src/update/tray.rs#L14-L42) |
| 取得と準備 | 配布元から版と資材の名前・URLを取得。置換先が書込み可能ならポータブル版を優先し、不可なら対応するインストーラーが必要。ポータブル版は取得・展開・実行ファイル検出を経る。Rust側のこの経路では署名や期待ダイジェストとの照合を確認できない。 | [リリース](../../llmlb/src/update/github.rs#L19-L67)、[選択](../../llmlb/src/update/platform.rs#L89-L126)、[取得](../../llmlb/src/update/download.rs#L22-L54)、[準備](../../llmlb/src/update/payload.rs#L135-L176) |
| 受付停止 | 通常は適用前に再確認し、照会失敗時に既存状態やキャッシュを使う場合がある。実行終了待ちは最大300秒、時間切れで受付を再開。強制は準備済みの版で再確認を省き、中断通知後に最大3秒待って続行する。 | [適用要求](../../llmlb/src/update/manager.rs#L563-L609)、[実行中の扱い](../../llmlb/src/update/apply.rs#L153-L225) |
| 置換と復旧 | ポータブル版は再起動後、約30秒を期限に `/api/version` のHTTP成功を確認する。版の一致は検査しない。失敗時にバックアップ復旧を試みる。手動切戻しには `.bak` が必要。Windowsの補助処理は段階や失敗を記録する。 | [置換](../../llmlb/src/update/file_replace.rs#L46-L91)、[応答確認](../../llmlb/src/update/helper.rs#L309-L331)、[手動復旧](../../llmlb/src/update/helper.rs#L493-L510)、[補助ログ](../../llmlb/src/update/helper_log.rs#L6-L34) |
| インストーラー | Windowsの事前検査では管理者権限への昇格が必要な場合に手動実行を案内。macOSでは権限を求めてパッケージを実行する。いずれもポータブル版と同じHTTP確認・復旧を仮定しない。 | [事前検査](../../llmlb/src/update/installer_preflight.rs#L6-L22)、[Windows](../../llmlb/src/update/windows_installer.rs#L559-L582)、[macOS](../../llmlb/src/update/macos_installer.rs#L11-L32)、[分岐](../../llmlb/src/update/helper.rs#L389-L455) |

関連する既存テストには[版の解釈](../../llmlb/src/update/tests/version.rs#L4-L29)、[資材の選択](../../llmlb/src/update/tests/platform_assets.rs#L203-L261)、[取得エラー](../../llmlb/src/update/tests/payload_download.rs#L203-L224)、[バックアップ復旧](../../llmlb/src/update/tests/restart_helper.rs#L7-L67)がある。OSごとの実機更新や署名検証の成功を意味しない。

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
- [ ] AC-013 （US-001、FR-003、FR-010、FR-017）**Given** 別の利用者の試験用レコードに要求文と応答文があり、Viewerがパスワード変更を済ませた状態で **When** 画面と履歴APIの出力を照合する。 **Then** Requestsタブは非表示だが、一覧・詳細・JSONには該当本文が含まれ、CSVには本文列がない。現行の欠陥である。
- [ ] AC-014 （US-004、FR-015、FR-018）**Given** 日次通知が当日に成功し、送信済み日が保存されているとき **When** 同日中に設定時刻を変えて再判定する。 **Then** 同日分は再送しない。Offlineへの遷移通知とは独立している。
- [ ] AC-015 （US-004、FR-016、FR-019、NFR-003）**Given** 前の手動確認から40秒経過し画面の待ち時間が終了したとき **When** 同じサーバーで再び手動確認する。 **Then** API側の60秒の制限内なので429となる。推論の混雑判定とは関係しない。
- [ ] AC-016 （US-004、FR-020）**Given** ポータブル版で旧版のバックアップがないとき **When** 手動の切戻し可否を確認する。 **Then** 切戻し不可となり、旧版の復元処理を開始できない。

## 非機能要件

| ID | 観測できる制約・確認範囲 | 根拠 |
| --- | --- | --- |
| NFR-001 | 通常のポーリング設定は概要がWebSocket接続時10秒・他5秒、活動が1秒、当日UTC件数が5秒。ViewerはWebSocketを使わない。受信時刻の保証ではない。 | [useDashboardViewModel.ts L32](../../llmlb/src/web/dashboard/src/viewmodels/useDashboardViewModel.ts#L32-L95)、[useDashboardDataViewModel.ts L41](../../llmlb/src/web/dashboard/src/viewmodels/useDashboardDataViewModel.ts#L41-L90) |
| NFR-002 | LBログの取得は200件、更新は5秒。モデル検索は300ミリ秒後に最大20件。個別のダウンロード進捗は2秒間隔。 | [useLogViewerViewModel.ts L30](../../llmlb/src/web/dashboard/src/viewmodels/useLogViewerViewModel.ts#L30-L78)、[useModelAddWizardViewModel.ts L63](../../llmlb/src/web/dashboard/src/viewmodels/useModelAddWizardViewModel.ts#L63-L90)、[useModelDownloadDialogViewModel.ts L57](../../llmlb/src/web/dashboard/src/viewmodels/useModelDownloadDialogViewModel.ts#L57-L111) |
| NFR-003 | 手動更新確認の間隔は画面で30秒、サーバーで60秒。適用確認待ちが最長5分に達すると注意表示。成功とは扱わない。 | [useSystemUpdateViewModel.ts L8](../../llmlb/src/web/dashboard/src/viewmodels/useSystemUpdateViewModel.ts#L8-L9)、[useSystemUpdateViewModel.ts L129](../../llmlb/src/web/dashboard/src/viewmodels/useSystemUpdateViewModel.ts#L129-L198)、[useSystemUpdateViewModel.ts L207](../../llmlb/src/web/dashboard/src/viewmodels/useSystemUpdateViewModel.ts#L207-L249)、[サーバー](../../llmlb/src/api/system.rs#L90-L119) |

## 成功基準

- SC-001　Adminの6タブとViewerの簡易表示を同じURLで照合できる。
- SC-002　画面の非表示、操作の受付、サーバーでの完了を別々に確認できる。

## エッジケースと既存仕様との差異

- [#947](https://github.com/akiojin/llmlb/issues/947#issuecomment-6534004215)・[#1005](https://github.com/akiojin/llmlb/issues/1005#issuecomment-7354990181)・[#1011](https://github.com/akiojin/llmlb/issues/1011) にある組織管理、組織別の統計やキュー編集はない。過去のGUI提案は現行のナビゲーションを表さない。
- Viewerの履歴本文への到達（AC-013）と、Adminに限定した監査ログを区別する。認可の変更に際してはLB Playgroundの分布照合が要求履歴を使う点にも注意する。
- 接続先の詳細編集欄では監視間隔5〜3600秒、推論タイムアウト10〜600秒が示される。監視間隔は[作成API](../../llmlb/src/api/endpoints.rs#L553-L559)で10〜300秒の検査がある。[更新時](../../llmlb/src/api/endpoints.rs#L883-L885)には同じ範囲検査を確認できず、実際の巡回は全体設定。RequestsのTokens列は[一覧用変換](../../llmlb/src/web/dashboard/src/viewmodels/useDashboardViewModel.ts#L81-L95)で値が渡らず、未表示になる。

## 未決定

> **[統合後の判断](../README.md#observed-questions)**（下記の設問は第3版当時の原文）　Q-09ではViewerに本文・LBログを返さないことを確定した（O-17）。本文保存の例外条件はO-11で確認する。Q-10は画面・登録・更新の監視間隔を10〜300秒に統一することで確定した。

- Q-09　[NEEDS CLARIFICATION: Viewerに許す履歴・ログ・統計の閲覧範囲と本文へのアクセスをどう定めるか。]
- Q-10　[NEEDS CLARIFICATION: 画面と登録・更新APIの監視間隔を統一する際、既存の範囲外の値をどう移行し、ノード別巡回の負荷をどう検証するか。]

## 関連資料

[仕様索引](../README.md) ／ [SPEC-93f145d3 エンドポイント選択・キュー・配分制御](../SPEC-93f145d3/spec.md) ／ [SPEC-30cb8020 認証・アカウント・APIキーと組織の扱い](../SPEC-30cb8020/spec.md) ／ [SPEC-f9a001de Endpoint／Load Balancer Playground](../SPEC-f9a001de/spec.md) ／ [SPEC-f8f85227 監査ログの記録・検索・検証](../SPEC-f8f85227/spec.md)。両席の評価との対応は B-03、B-10、B-17、B-21、B-22／G-01、G-14、G-15。

<!-- artifact:spec END -->
