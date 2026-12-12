# llmlb 現行仕様（as-is）

2026-12-13 時点のローカルドラフト。対象は `work/gui-refresh` の `b2b0dff77ccf2cc96a3b98f637f4168de7896b45` とその `llmlb/`。実装の挙動を基準とし、過去のIssue、未統合の実装、GUIモック、目標構成との違いを各仕様の末尾に記録した。

## 仕様一覧

全6件に、19件のユーザーシナリオ、65件の機能要件、67件の受け入れ基準、18件の非機能要件がある。受け入れ基準のチェック欄は再現確認用。コード上の根拠と既存テストへの参照を、個々の基準の実行済み判定とは区別する。

| 仕様ID | タイトル | 受け入れ基準 | 関連する既存テストの例 |
| --- | --- | --- | --- |
| [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | 推論プロキシの受付・転送・再試行 | 11件 | [モデル名と入力](../llmlb/src/api/openai/tests/payload.rs#L27-L98)、[再試行の判定](../llmlb/src/api/proxy.rs#L820-L856) |
| [SPEC-93f145d3](SPEC-93f145d3/spec.md) | エンドポイント選択・キュー・配分制御 | 11件 | [Chatの並行転送](../llmlb/tests/contract/queueing_test.rs#L111-L172)、[空き・待機・時間切れ](../llmlb/src/api/proxy.rs#L1373-L1470) |
| [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 認証・アカウント・APIキーと組織の扱い | 12件 | [登録申請](../llmlb/tests/contract/registration_requests_api_test.rs)、[最終管理者](../llmlb/tests/e2e-playwright/specs/auth/last-admin-protection.spec.ts)、[再設定](../llmlb/tests/e2e-playwright/specs/auth/password-reset.spec.ts) |
| [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | Dashboard の監視・管理画面 | 12件 | [Dashboard](../llmlb/src/web/dashboard/src/pages/Dashboard.test.tsx)、[管理操作](../llmlb/tests/e2e-playwright/specs/dashboard/admin-modals-viewmodel.spec.ts)、[接続先](../llmlb/src/web/dashboard/src/components/dashboard/EndpointTable.test.tsx) |
| [SPEC-f9a001de](SPEC-f9a001de/spec.md) | Endpoint／Load Balancer Playground | 10件 | [指定先](../llmlb/src/web/dashboard/src/pages/EndpointPlayground.test.tsx)、[LB](../llmlb/src/web/dashboard/src/pages/LoadBalancerPlayground.test.tsx) |
| [SPEC-f8f85227](SPEC-f8f85227/spec.md) | 監査ログの記録・検索・検証 | 11件 | [画面と権限](../llmlb/src/web/dashboard/src/pages/AuditLog.test.tsx#L36-L122)、[統合検索](../llmlb/src/api/audit_log.rs#L745-L798)、[空の鎖](../llmlb/src/api/audit_log.rs#L1231) |

## 識別子と版の扱い

- リポジトリの旧テンプレート（`84994652` の親コミットの `templates/spec-template.md`）にある `SPEC-` とUUID先頭8桁を使用した。新しい集約範囲に対するローカルIDで、GitHub Issue番号や既存の個別機能のIDを付け替えない。gwt の spec 本文に合わせ、各文書にユーザーシナリオ、機能要件、受け入れ基準、成功基準と要確認箇所を置いた。
- **仕様IDは改版・改題・実装更新でも固定**。版だけを更新する。基準の完全な識別子は、例えば `SPEC-93f145d3/AC-004`。US（シナリオ）、FR（機能要件）、AC（受け入れ基準）、NFR（非機能要件）、SC（成功基準）は仕様内で固定し、廃止後に再利用しない。意味が変わる条件は別IDを追加する。
- 受け入れ基準はGivenで前提、Whenで操作、Thenで観測結果を示す。各行にUS・FR・該当するNFRを併記する。非機能要件は既定値、実装上の制約、保証できない範囲を扱う。未測定の性能目標や将来の契約値は置いていない。

## 画面と入口の対応

画面の基準は[ビルド入口](../llmlb/src/web/dashboard/vite.config.ts#L31-L47)と[ハッシュの解釈](../llmlb/src/web/dashboard/src/App.tsx#L14-L96)。HTMLとハッシュは `/dashboard/` からの相対表記。

| 入口 | 画面 | 仕様 |
| --- | --- | --- |
| login.html、register.html | Login、Register | SPEC-30cb8020 |
| change-password.html、forgot-password.html、reset-password.html | Change Password、Forgot Password、Reset Password | SPEC-30cb8020 |
| 既定の画面、?tab=… | Dashboardの概要、Endpoints、Models、Usage、Requests、Traffic、System | SPEC-6d1e2454 |
| ヘッダー・更新バナー・行の詳細 | API Keys、Manage Users、通知、Settings、接続先詳細・モデル追加 | SPEC-6d1e2454 |
| #playground/接続先ID、#lb-playground?model=… | Endpoint Playground、Load Balancer Playground | SPEC-f9a001de |
| #audit-log | Audit Log | SPEC-f8f85227 |

## 過去仕様と評価書の読み方

- [自席の評価書](../docs/business-architecture/assessment.md)の§10・§11（B番号）と、`work/gui-refresh-claude` の `fb9e0a6c` にある同じパスの評価書§3・§4・§10（F・G・C・X番号）を照合した。両版の `llmlb/` は同じGitツリー `50c6c295`。コードへの相対リンクの行番号は冒頭の評価基準に対応する。
- [#947](https://github.com/akiojin/llmlb/issues/947#issuecomment-6534004215) の組織・帰属、[#949](https://github.com/akiojin/llmlb/issues/949) の月間上限、[#1005](https://github.com/akiojin/llmlb/issues/1005#issuecomment-7354990181) と [#1011](https://github.com/akiojin/llmlb/issues/1011) の待機設定は、この基準版に一式が実装されていない。既に決定済みの待機値や巡回順は、未決定事項に含めない。
- 現行の記録欠落、権限の不足、混雑エラー等を将来仕様の要件に自動継承しない。具体的な差異は各仕様の「エッジケースと既存仕様との差異」を参照する。
- [#947 の現行仕様](https://github.com/akiojin/llmlb/issues/947#issuecomment-6534004215)は単一所属（0または1組織）だが、[2026-12-13 のオーナー決定](https://github.com/akiojin/llmlb/issues/947#issuecomment-7657176749)により GitHub 式の複数所属へ変更予定。組織ごとのロール、選択中の組織に基づく認可と使用量の帰属は to-be 側で扱う（[SPEC-30cb8020](SPEC-30cb8020/spec.md)）。

## 未決定一覧

全14件。Q番号は仕様をまたいで一意とし、各仕様の要確認箇所と同じ判断を指す。現行挙動から決められない運用条件・契約・仕様の選択だけを列挙する。

複数所属への変更は決定済みのため、未決定件数に含めない。既存の未帰属キーと過去の利用記録の移行は引き続き Q-06 で扱う。

| ID | 担当仕様 | 未決定事項 |
| --- | --- | --- |
| Q-01 | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | 全候補の混雑拒否が続くとき、未実行と判断する条件と接続維持の限界をどう定めるか。 |
| Q-02 | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | 本文の保存、保持期限、クラウド転送を許す対象と承認者をどう決めるか。 |
| Q-03 | [SPEC-93f145d3](SPEC-93f145d3/spec.md) | 同時接続と同時実行のどちらを何単位で制限し、再送やストリームをどう数えるか。 |
| Q-04 | [SPEC-93f145d3](SPEC-93f145d3/spec.md) | 専有・共有の許可範囲、CCS優先と公平利用をどの容量に適用するか。 |
| Q-05 | [SPEC-93f145d3](SPEC-93f145d3/spec.md) | ノードごとの実効容量と混雑の基準を何で測り、要求側の失敗とノード障害をどう分けるか。 |
| Q-06 | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 既存の未帰属キーと過去の利用記録をどの時点でどう移行し、誰が管理するか。 |
| Q-07 | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 失効情報を確認できない場合の扱いと、降格時に既存キーへ変更を反映する期限をどう定めるか。 |
| Q-08 | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 再設定情報の本人への引渡し、既存ログの保護、管理者の本人確認に何を要求するか。 |
| Q-09 | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | Viewerに許す履歴・ログ・統計の閲覧範囲と本文へのアクセスをどう定めるか。 |
| Q-10 | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | ノード別の監視間隔は画面、登録時の検査、実際の全体巡回のどれを基準に統一するか。 |
| Q-11 | [SPEC-f9a001de](SPEC-f9a001de/spec.md) | LBの会話をブラウザに保存するか。保存する場合、本文・添付の保持とログアウト時の消去をどう扱うか。 |
| Q-12 | [SPEC-f9a001de](SPEC-f9a001de/spec.md) | 接続先直接指定と負荷試験を誰に許し、実推論をどの利用者・組織の枠に帰属させるか。 |
| Q-13 | [SPEC-f8f85227](SPEC-f8f85227/spec.md) | どの操作について変更前後を必須にし、記録不能時に処理を成立させるか。 |
| Q-14 | [SPEC-f8f85227](SPEC-f8f85227/spec.md) | 監査とアーカイブの最終保持期限、完全性を証明する対象、検証権限をどう定めるか。 |
