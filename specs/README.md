# llmlb 現行仕様（as-is）と再設計の判断記録

再設計の判断は[相互レビュー統合結果（正本）](#review-decisions)と[対立4点の最終状態](#review-agreements)を参照。 [配置・採番](#spec-layout) ／ [TENの仕様ID](#ten-index) ／ [第3版の14問と現在の判断](#observed-questions) ／ [組織管理の決定](#org-decisions) ／ [形式点検・TEN監査](../docs/business-architecture/ten-spec-audit.md)

[2026-12-16 本人決定4件](#owner-20261216)と[両席の議論で推奨が一致した5件](#debate-decisions)を別々に記録する。製品言語（UL-22）は[19:41の本人決定で英語](../docs/interviews/decision-materials.md#ul-22)。

現行仕様は2026-12-13 時点のローカルドラフト。対象は `work/gui-refresh` の `b2b0dff77ccf2cc96a3b98f637f4168de7896b45` とその `llmlb/`。実装の挙動を基準とし、過去のIssue、未統合の実装、GUIモック、目標構成との違いを各仕様の末尾に記録した。

## 仕様一覧

ファイルやディレクトリから探す場合は[コード → SPEC 対応表](#spec-map)と検査手順を参照。

第2版は[再設計骨子との相互レビュー第1ラウンド](../docs/business-architecture/spec-review-round-1.md)で確認した現行挙動を補足した。初版 `36dbc520` と同じコードを対象に、仕様ID・受け入れ基準IDを維持した。骨子の領域IDと将来仕様の固定IDは[将来仕様の一覧](#ten-index)を参照。

第3版は[相互レビュー第2ラウンド](../docs/business-architecture/spec-review-round-2.md)を反映した。実装基準は同一。削除済みAdminのJWTとViewerの本文閲覧を**現行の認可上の欠陥**として記録した（[認証 AC-013](SPEC-30cb8020/spec.md)、[Dashboard AC-013](SPEC-6d1e2454/spec.md)）。後続仕様では拒否を検証する。

全6件に、19件のユーザーシナリオ、79件の機能要件、82件の受け入れ基準、18件の非機能要件がある。受け入れ基準のチェック欄は再現確認用。コード上の根拠と既存テストへの参照を、個々の基準の実行済み判定とは区別する。

| 仕様ID | タイトル | 受け入れ基準 | 関連する既存テストの例 |
| --- | --- | --- | --- |
| [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | 推論プロキシの受付・転送・再試行 | 13件 | [モデル名と入力](../llmlb/src/api/openai/tests/payload.rs) `extract_model_returns_model_string`、[429の再試行判定](../llmlb/src/api/proxy.rs) `failover_retryable_for_too_many_requests` |
| [SPEC-93f145d3](SPEC-93f145d3/spec.md) | エンドポイント選択・キュー・配分制御 | 13件 | [Chatの並行転送](../llmlb/tests/contract/queueing_test.rs) `concurrent_request_is_forwarded_without_queue_wait`、[待機の時間切れ](../llmlb/src/api/proxy.rs) `select_with_queue_falls_back_after_timeout_when_never_free` |
| [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 認証・アカウント・APIキーと組織の扱い | 15件 | [登録申請](../llmlb/tests/contract/registration_requests_api_test.rs)、[最終管理者](../llmlb/tests/e2e-playwright/specs/auth/last-admin-protection.spec.ts)、[再設定](../llmlb/tests/e2e-playwright/specs/auth/password-reset.spec.ts) |
| [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | Dashboard の監視・管理画面 | 16件 | [Dashboard](../llmlb/src/web/dashboard/src/pages/Dashboard.test.tsx)、[管理操作](../llmlb/tests/e2e-playwright/specs/dashboard/admin-modals-viewmodel.spec.ts)、[接続先](../llmlb/src/web/dashboard/src/components/dashboard/EndpointTable.test.tsx) |
| [SPEC-f9a001de](SPEC-f9a001de/spec.md) | Endpoint／Load Balancer Playground | 13件 | [指定先](../llmlb/src/web/dashboard/src/pages/EndpointPlayground.test.tsx)、[LB](../llmlb/src/web/dashboard/src/pages/LoadBalancerPlayground.test.tsx) |
| [SPEC-f8f85227](SPEC-f8f85227/spec.md) | 監査ログの記録・検索・検証 | 12件 | [画面と権限](../llmlb/src/web/dashboard/src/pages/AuditLog.test.tsx) `denies access to non-admin users without requesting entries`、[統合検索](../llmlb/src/api/audit_log.rs) `test_list_audit_logs_include_archive_with_search`、[空の鎖](../llmlb/src/api/audit_log.rs) `test_verify_hash_chain_empty_returns_valid` |

テスト例の行番号は改版でずれるため、上表ではファイルとテスト名で特定する。改版時は名前の一致を新旧のコードで確認する。例えば `git grep -n -F failover_retryable_for_too_many_requests b2b0dff7 -- llmlb/src/api/proxy.rs` と、改版候補のコミットでの結果を比較し、改名・削除・検査内容の変更を追う。本文の行リンクは冒頭のコード基準で読み、改版後のコードとの一致は別に確認する。

## 識別子と版の扱い

- リポジトリの旧テンプレート（`84994652` の親コミットの `templates/spec-template.md`）にある `SPEC-` とUUID先頭8桁を使用した。新しい集約範囲に対するローカルIDで、GitHub Issue番号や既存の個別機能のIDを付け替えない。gwt の spec 本文に合わせ、各文書にユーザーシナリオ、機能要件、受け入れ基準、成功基準と要確認箇所を置いた。
- **仕様IDは改版・改題・実装更新でも固定**。版だけを更新する。基準の完全な識別子は、例えば `SPEC-93f145d3/AC-004`。US（シナリオ）、FR（機能要件）、AC（受け入れ基準）、NFR（非機能要件）、SC（成功基準）は仕様内で固定し、廃止後に再利用しない。意味が変わる条件は別IDを追加する。

- 参照元を保存するときは文書の版とコミットを添える。例は `as-is: SPEC-93f145d3/FR-003`（第2版、`8c692685`）。将来仕様が別の振る舞いを定める場合も、参照した版の観測結果は変更しない。
- 将来仕様は不変の仕様IDと検索用の領域IDを併記する。本文の下位IDは3桁とする（[P-02・T-4](#review-agreements)）。現行6件のIDは維持する。
- 受け入れ基準はGivenで前提、Whenで操作、Thenで観測結果を示す。各行にUS・FR・該当するNFRを併記する。非機能要件は既定値、実装上の制約、保証できない範囲を扱う。未測定の性能目標や将来の契約値は置いていない。

<a id="spec-layout"></a>

## gwt形式と将来仕様（to-be）の受け入れ

### 配置と採番

| 区分 | 本文のパス | 参照の仕方 |
| --- | --- | --- |
| 現行（as-is） | `specs/SPEC-<小文字16進8桁>/spec.md` | 既存6件のIDを固定する。例は `as-is: SPEC-30cb8020/AC-005`（第3版、`8386bcf3`、コード `b2b0dff7`）。 |
| 将来（to-be） | `specs/SPEC-<小文字16進8桁>/spec.md` | 新しい仕様IDを発行し、別名に `SPEC-<領域>-<3桁連番>` を使う。例は `SPEC-46feb631/AC-020`（`SPEC-TEN-002/AC-020`）。 |

- 1仕様1ディレクトリ。UUID先頭8桁で既存IDと重複しないことを確認し、ディレクトリ名・本文の表題・索引の仕様IDを一致させる。領域IDは下表の英大文字の領域ごとに001から採番し、本文との対応を登録後は固定する。依存順や製品の版で改番しない。計画や作業一覧を作る場合は同じ場所に `plan.md`・`tasks.md` を置く。
- 下位IDは仕様内の3桁連番。骨子から本文に移すときは[合意T-4](#review-agreements)のとおり、参照元の版と意味を照合して0埋めする。例は組織の `AC-20`（旧骨子 `09b3a15f`）→ `SPEC-46feb631/AC-020`（TEN-002）。廃止・分割・統合時は日付、理由、後継IDを残し、欠番を再利用しない。Issue番号、決定番号、現行SPECのIDも維持する。
- 索引では現行の仕様一覧と将来の一覧を分ける。将来の本文を取り込んだらIDから相対リンクを張り、版・状態・対象段階・依存先・関連Issueを更新する。状態は草案、承認済み、実装中、完了、廃止を区別する。本文の冒頭の表は草案を「下書き（to-be）」、現行仕様では「下書き（as-is）」と書き、索引の「草案」と同じ状態を指す。Issueとの承認手順はP-01を参照。

### 領域の分け方

振る舞いを決定する領域に要件と合否条件を置く。他領域は完全なIDで参照し、同じ規則を別番号で重複定義しない。例えば所属の判定はTEN、操作結果の表示はUI、変更の監査はAUDが担う。

| 領域 | 責務 |
| --- | --- |
| CORE | 共通原則・用語・横断的な非機能要件 |
| TEN | 組織、アカウント、所属、ロール、認可、認証情報の帰属と失効 |
| SEC | 秘密情報、接続元、推論と管理の入口 |
| DATA | 顧客データの保存、転送、実行環境の隔離 |
| ALC | 同時実行枠、待機、配分、ノード選択、再送 |
| MET | 利用台帳、集計、容量の計測 |
| AUD | 管理操作の監査証跡と完全性 |
| AVL | 冗長化、障害時の切替と復旧 |
| OPS | 監視、保守、モデル・本体の更新 |
| UI | 運用・管理画面、組織切替、権限別の表示と操作 |

### 本文の点検条件

1. `spec.md` の本文を1組の `<!-- artifact:spec BEGIN -->` と `<!-- artifact:spec END -->` で囲む。仕様ID、タイトル、状態、版、日付、変更履歴、出典を記す。承認者は承認時に記録する。索引は本文の件数に含めない。
2. 目的・範囲と対象外・用語・利用シナリオ・機能要件・成功基準・例外・依存先を明記する。ACには固定ID、前提（Given）、操作（When）、観測できる結果（Then）を置き、該当するUS・FR・NFRに対応付ける。権限は許可と拒否の両方を試せる形にする。
3. **全仕様に「非機能要件」節とNFRを最低1件必須とする。** 対象、条件、合否の判定方法を示す。横断NFRを参照する場合も当該仕様で何を検証するかを書く。未測定の値は未決定として扱う。
4. 「未決定」節に判断ID、`[NEEDS CLARIFICATION: 具体的な問い]`、確認先または決め手を置く。該当なしは「なし」と記す。確定後はIDを保って決定日・決定者・理由・反映先を記す。過去の設問を再び未決定扱いにしない。
5. 「対象コード」と「現行仕様との対応」に、既存パス、該当する現行SPEC・ACと版、維持／変更／廃止／新規の区分、移行・回帰試験を記す。現行の欠陥を拒否に変える場合も旧ACを保存する。未実装の責務を明記し、計画上のファイル名を実在する根拠にしない。

<a id="ten-index"></a>

### 将来仕様の一覧と現行仕様との対応

2026-12-16、`work/gui-refresh` の `24ad0250` とClaude席の `9d4196f1` を突き合わせ、将来仕様8件を統合した。2026-12-17にAUD-001・AVL-001を追加し、2026-12-19にSEC-002・DATA-001を取り込んで計12件。2026-12-21にALC-004を追加して計13件。いずれも下書き（to-be）。旧版の番号は各本文の「旧IDとの対応」で読み替える。

- `24ad0250` のTEN-001・002、UI-001・002・003を維持した。Claude席の照合（`1d92fc6a:docs/business-architecture/debate-undecided/ui001-v5-diff.md`）は、これより前の `2a02693c` が対象。UI-001版6には同席の版5の招待導線（FR-023・025、AC-023・026〜028）と[本人決定の製品言語](../docs/interviews/decision-materials.md#ul-22)が含まれる。
- Claude席のALC-001版5・ALC-007版3を取り込み、両席のALC-002版5を[版6に統合](SPEC-2fb5b95e/spec.md#alc-002-v6)した。[UL-21](#debate-decisions)の保存競合はFR-023・AC-034〜036を維持し、[AL-18の本人決定](../docs/business-architecture/alc-spec-audit.md#al-18)による取り出し順にはFR-024・AC-037〜039を割り当てた。[旧版との対応](../docs/business-architecture/alc-spec-audit.md#merged-alc)はコミット単位で確認できる。

| 領域ID | 仕様ID | タイトル・段階 | 版・状態 | 依存・出典 | 現行からの移行・回帰の基点 |
| --- | --- | --- | --- | --- | --- |
| `SPEC-TEN-001` | [`SPEC-33142d58`](SPEC-33142d58/spec.md) | アカウント・認証・APIキー（M1） | 5・草案 | SPEC-TEN-002、SPEC-AUD-001、#913、#947 | [認証 AC-002〜005・009〜015](SPEC-30cb8020/spec.md)。登録・承認と最後の全体管理者保護、JWTの失効、キーの発行・失効と利用者の判定。対応表18行（現行の認証と共通） |
| `SPEC-TEN-002` | [`SPEC-46feb631`](SPEC-46feb631/spec.md) | 組織・所属・組織ロールと閲覧範囲（M1） | 16・草案 | SPEC-TEN-001、#913、#947 | [認証 AC-004・005・010・011](SPEC-30cb8020/spec.md)。組織の作成・改名・複数所属・組織管理者への委任、選択した組織の認可範囲、キーの帰属と共有キー停止。対応表10行 |
| `SPEC-ALC-001` | [`SPEC-0c7ba206`](SPEC-0c7ba206/spec.md) | 組織の同時実行枠と組織枠待ち（M2） | 5・草案 | SPEC-ALC-002、#949、#1005、#1011 | [配分](SPEC-93f145d3/spec.md)（本文が名指し）、[推論](SPEC-0287c2d1/spec.md)。現行に組織枠はなく、新規 |
| `SPEC-ALC-002` | [`SPEC-2fb5b95e`](SPEC-2fb5b95e/spec.md) | ノード混雑待ちのキュー（M2） | 6・草案 | SPEC-ALC-001、SPEC-ALC-007、SPEC-TEN-002、SPEC-AUD-001、#1005、#1011 | [配分](SPEC-93f145d3/spec.md)の待機と時間切れ（本文が名指し）、[推論](SPEC-0287c2d1/spec.md)、[Dashboard](SPEC-6d1e2454/spec.md) |
| `SPEC-ALC-004` | [`SPEC-a662f643`](SPEC-a662f643/spec.md) | プールと専有提供（M2） | 18・草案 | SPEC-TEN-002、SPEC-ALC-001、SPEC-ALC-002、SPEC-ALC-007、SPEC-DATA-001、SPEC-AUD-001、O-09 | [推論](SPEC-0287c2d1/spec.md)・[配分](SPEC-93f145d3/spec.md)の候補選択と再試行に組織別の許可を適用する（TM-04）。移行は隔離したDBの写しで検査する方式に確定（Q-A4-06）。本番移行と各DB削除は個別の実行許可を要し、台帳の人物IDで照合する（FR-013）。台帳と独立した再認証を経て本人のみ自己承認可（Q-A4-09） |
| `SPEC-ALC-007` | [`SPEC-9fea2aaa`](SPEC-9fea2aaa/spec.md) | ノード容量とTPSによる選択（M3） | 3・草案 | SPEC-ALC-002、#1005 | [配分](SPEC-93f145d3/spec.md)のTPS順の選択（本文が名指し） |
| `SPEC-AUD-001` | [`SPEC-a826b293`](SPEC-a826b293/spec.md) | 管理操作の監査と完全性（M1〜M2） | 24・草案 | SPEC-TEN-001・002、Q-13・Q-14、T-2、#583 | [監査](SPEC-f8f85227/spec.md) AC-001〜012、[認証](SPEC-30cb8020/spec.md) AC-011・013。管理変更と監査の同時確定、削除済みIDの無期限保持と完全性の検証 |
| `SPEC-AVL-001` | [`SPEC-4c669dbd`](SPEC-4c669dbd/spec.md) | SQLite単体での復旧と可用性要件引き上げ時の移行（M4） | 19・草案 | SPEC-ALC-001・002、SPEC-MET-001（骨子）、SPEC-TEN-001・002、SPEC-AUD-001、SPEC-DATA-001、O-04・O-14 | [配分](SPEC-93f145d3/spec.md) AC-008・010・011・013、[認証](SPEC-30cb8020/spec.md)、[監査](SPEC-f8f85227/spec.md)。復元後の照合、PostgreSQL移行、切替構成での旧系隔離 |
| `SPEC-SEC-002` | [`SPEC-78a7e115`](SPEC-78a7e115/spec.md) | 入口・接続元・管理面の分離（M4） | 5・草案 | SPEC-TEN-001、SPEC-TEN-002、SPEC-DATA-001、SPEC-AUD-001、O-08 | [配分](SPEC-93f145d3/spec.md)の待受、[推論](SPEC-0287c2d1/spec.md) FR-002・NFR-001、[監査](SPEC-f8f85227/spec.md)の送信元、[認証](SPEC-30cb8020/spec.md) FR-010。現行は平文の単一待受で管理と推論を同居させ、転送ヘッダーを優先する |
| `SPEC-DATA-001` | [`SPEC-de1fe3e3`](SPEC-de1fe3e3/spec.md) | 推論本文の保存方針と外部転送の制御（M0） | 5・草案 | SPEC-SEC-002、SPEC-TEN-002、SPEC-AUD-001、O-08、O-11、O-13、O-17、O-21、Q-13 | [推論](SPEC-0287c2d1/spec.md) FR-003・FR-007・FR-010・AC-003、[Dashboard](SPEC-6d1e2454/spec.md) FR-017・AC-013、[Playground](SPEC-f9a001de/spec.md) FR-007・AC-006。現行は組織ごとのクラウド転送の許可がなく、Viewer がAPIから本文を取得できる |
| `SPEC-UI-001` | [`SPEC-5165f92f`](SPEC-5165f92f/spec.md) | 管理画面の情報設計と権限別の表示（M1） | 7・草案 | SPEC-TEN-001、SPEC-TEN-002 | [Dashboard](SPEC-6d1e2454/spec.md)、[Playground](SPEC-f9a001de/spec.md)、[監査](SPEC-f8f85227/spec.md)、[認証](SPEC-30cb8020/spec.md)（対応表で共通）。[画面と入口の対応](#画面と入口の対応)の全入口が移行の対象 |
| `SPEC-UI-002` | [`SPEC-e85ab89a`](SPEC-e85ab89a/spec.md) | 運用画面（M1〜M3） | 8・草案 | SPEC-UI-001、SPEC-TEN-002、SPEC-ALC-001・002・007、#1005 | [Dashboard](SPEC-6d1e2454/spec.md)の監視画面、[Playground](SPEC-f9a001de/spec.md)（対応表で共通） |
| `SPEC-UI-003` | [`SPEC-b0453ec1`](SPEC-b0453ec1/spec.md) | テナント管理・設定・監査画面（M1〜M2） | 9・草案 | SPEC-UI-001、SPEC-UI-002、SPEC-TEN-001、SPEC-TEN-002、SPEC-ALC-002、#913、#947、#1005 | [認証](SPEC-30cb8020/spec.md)のユーザー・キー管理、[監査](SPEC-f8f85227/spec.md)、[Dashboard](SPEC-6d1e2454/spec.md)の設定（対応表で共通） |

[コード → SPEC 対応表](#spec-map)には現行IDに加えてTEN-001を18行、TEN-002を10行、ALC-001を3行、ALC-002を5行、ALC-004を9行、ALC-007を3行、UI-001を3行、UI-002を3行、UI-003を7行、AUD-001を15行、AVL-001を11行、SEC-002を4行、DATA-001を7行に登録した（重複を含む）。ALC-001・007の「コード対応」にある登録手順は実施済み。未実装のパスはファイルの追加時に登録する。

| 現行の起点 | 主な照合先 | 照合する責務 |
| --- | --- | --- |
| [登録・承認](../llmlb/src/db/registration_requests.rs)、[ユーザー](../llmlb/src/db/users.rs)、[初期管理者](../llmlb/src/auth/bootstrap.rs)、[管理経路](../llmlb/src/api/router/auth.rs) | TEN-001（`SPEC-33142d58`） | アカウントの承認・作成・削除とシステムロールの管理。登録申請と承認は K-07 で廃止予定 |
| [認可](../llmlb/src/auth/middleware.rs)、[キー](../llmlb/src/api/api_keys.rs)、[外部キー](../llmlb/migrations/001_init.sql)、[監査主体](../llmlb/src/audit/middleware.rs) | TEN-001（`SPEC-33142d58`）とTEN-002（`SPEC-46feb631`） | 発行者・利用者の権限と失効はTEN-001、所属・帰属組織はTEN-002 |
| [モデル](../llmlb/src/api/router/models.rs)、[Dashboard](../llmlb/src/api/router/dashboard.rs)、[配信](../llmlb/src/api/dashboard_ws.rs)、[画面のキャッシュ](../llmlb/src/web/dashboard/src/lib/queryKeys.ts) | TEN-002（`SPEC-46feb631`） | 組織切替、直接参照、権限変更後の閲覧範囲。本文の対応表にない確認先も含む。 |
| 組織・所属の永続化、組織管理者による招待・所属変更 | TEN-002（`SPEC-46feb631`） | 本流は未実装。実装後に実在するパスを登録する。 |
| [推論の入口](../llmlb/src/api/proxy.rs)、[実行権](../llmlb/src/balancer/lease.rs)、[候補選択](../llmlb/src/balancer/manager.rs) | [ALC-001](SPEC-0c7ba206/spec.md) FR-013・014、[ALC-002](SPEC-2fb5b95e/spec.md) FR-020・024、[ALC-007](SPEC-9fea2aaa/spec.md) FR-008・SC-003 | 組織枠は到着順に与え、枠取得後のノード待ちでは空いたノードで処理できる要求の中で組織ごとの到着順を守る。空きへの通常送信と、混雑時に待てない場合の即時選択を区別する。 |
| [アクセス記録](../llmlb/src/audit/middleware.rs)、[ハッシュ検証](../llmlb/src/audit/hash_chain.rs)、[移管](../llmlb/src/db/audit_log/archive.rs) | [AUD-001](SPEC-a826b293/spec.md) FR-001・002・010〜012 | 管理監査とアクセス記録の分離、検証範囲、削除後のIDと事象の保全 |
| [DBの起動](../llmlb/src/bootstrap.rs)、[プロセスロック](../llmlb/src/lock/server_lock.rs)、[実行権](../llmlb/src/balancer/lease.rs) | [AVL-001](SPEC-4c669dbd/spec.md) FR-001〜008 | 単体復旧時の認可と枠の照合。DB移行と複数の配分主体の切替は適用条件を分ける |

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

<a id="assessment-sources"></a>

## 過去仕様と評価書の読み方

**TM-06への第2ラウンドの応答**　両評価書をそれぞれの調査時点の記録として残す。現在の設計判断は[統合結果](#review-decisions)と[将来仕様の本文](#ten-index)で確認する。行番号を引用するときは席、コミット、パスを併記する。

| 評価書 | このブランチでの読み方 | Claude席 `be99ae2c` でのファイル名 |
| --- | --- | --- |
| Codex席 | [assessment.md](../docs/business-architecture/assessment.md)。`317bbcc4` がClaude席収録版と一致し、`2a02693c` で本人決定を追記した | `docs/business-architecture/assessment-codex.md` |
| Claude席 | `git show be99ae2c:docs/business-architecture/assessment.md` で読む | `docs/business-architecture/assessment.md` |

- [自席の評価書](../docs/business-architecture/assessment.md)の§10・§11（B番号）と、`work/gui-refresh-claude` の `fb9e0a6c` にある同じパスの評価書§3・§4・§10（F・G・C・X番号）を照合した。両版の `llmlb/` は同じGitツリー `50c6c295`。コードへの相対リンクの行番号は冒頭の評価基準に対応する。
- [#947](https://github.com/akiojin/llmlb/issues/947#issuecomment-6534004215) の組織・帰属、[#949](https://github.com/akiojin/llmlb/issues/949) の月間上限、[#1005](https://github.com/akiojin/llmlb/issues/1005#issuecomment-7354990181) と [#1011](https://github.com/akiojin/llmlb/issues/1011) の待機設定は、この基準版に一式が実装されていない。既に決定済みの待機値や巡回順は、未決定事項に含めない。
- 現行の記録欠落、権限の不足、混雑エラー等を将来仕様の要件に自動継承しない。具体的な差異は各仕様の「エッジケースと既存仕様との差異」を参照する。
- [#947 の現行仕様](https://github.com/akiojin/llmlb/issues/947#issuecomment-6534004215)は単一所属（0または1組織）だが、[2026-12-13 のオーナー決定](https://github.com/akiojin/llmlb/issues/947#issuecomment-7657176749)により GitHub 式の複数所属へ変更予定。[TEN-002（SPEC-46feb631）](#ten-index)が所属・認可範囲を扱い、[TEN-001（SPEC-33142d58）](#ten-index)がアカウント・認証・APIキーを扱う。現行との違いは [SPEC-30cb8020](SPEC-30cb8020/spec.md) に記録した。

<a id="org-decisions"></a>

### 組織・アカウントの決定記録

2026-12-14のオーナー決定で、組織の作成・存続条件を追加し（K-02）、O-16の閲覧限定案を変更した（K-03）。組織ロールは所属単位、システムロールはアカウント単位で扱う。以下は決定の範囲と[TEN本文](#ten-index)で対応するAC。設計上の衝突と補うべき条件は[監査結果](../docs/business-architecture/ten-spec-audit.md#ten-review)を参照。

| 決定事項 | 確定した範囲 | TENで確認する受け入れ条件 |
| --- | --- | --- |
| 作成権限 | 組織を作成できるのは全体管理者（llmlb管理者）だけ。 | TEN-002/AC-034。組織管理者・メンバーによる作成をAPIでも拒否する。 |
| 組織名と改名（2026-12-21追補） | 作成・改名時の空欄と重複の拒否、全体管理者だけの改名、組織IDの維持と監査の同時確定は、Codex席が既存要件から整理したもの。本人決定ではない。 | #947 FR-001、[UI-003](SPEC-b0453ec1/spec.md) FR-003・004、`0793d1f5` の P-2。[TEN-002](SPEC-46feb631/spec.md) FR-044・AC-060〜062。 |
| 組織名の比較（2026-12-21本人決定） | アーカイブ済みの名前も重複に数える。前後の空白を除き、大文字小文字を同一視する。 | `e0af03bc:docs/interviews/usage-log.md`（15:20〜15:23）。[TEN-002](SPEC-46feb631/spec.md) FR-043・044、AC-059〜062。 |
| 組織名と確定順（2026-12-22） | 制御文字・不可視文字（異体字セレクターを含む）の入力時拒否は本人確認待ち（Q-T2-05）。確認までは暫定案どおり拒否を実装し、禁止文字に依存する部分は合否に使わない。検査後の比較はNFKC正規化、Unicodeのケースフォールディング、全角を含む前後の空白除去の順。内部の全角空白も半角空白と同じ扱いで、連続する空白はまとめない。保存値は前後の空白だけを除き1〜128文字。改名とアーカイブは組織ごとに直列化し、確定時の現在名で照合する。アーカイブ済みの改名は禁止。決定順序は2026-12-22の[アビサル判断（常設ルールの適用）](../docs/interviews/decision-materials.md#abyssal)。実測はQ-T2-05の確定を待たずに進める。先にQ-T2-05を決め、確定した規則での実測結果を確認してからQ-T2-04を決める。 | [利用ログ](../docs/interviews/usage-log.md)（2026-12-22、§19・版8の空白例・版9のX-01対応・§24・§26・§29・§32・§35・§38）。[TEN-002 版16](SPEC-46feb631/spec.md) FR-027・043・044、AC-059〜063、Q-T2-04・05。 |
| 作成時の必須登録 | 作成時に組織管理者を少なくとも1人登録する。 | TEN-002/AC-035。0人なら作成できない。登録が失敗した場合も管理者0人の組織が残らない。 |
| 管理者の常時在籍 | 各組織に常に1人以上の組織管理者を置く。最後の組織管理者の所属解除・降格は禁止する。 | TEN-002/AC-036、TEN-001/AC-014。Aに残る最後の1人を解除・降格できない。Bの管理者や所属のない全体管理者はAの人数に含めない。 |
| O-16　委任 | 組織管理者は自組織のメンバー追加、新規招待、所属解除、組織ロール変更ができる。 | TEN-002/AC-038・039・044・045・050、TEN-001/AC-020。4操作それぞれで自組織の権限を検査する。他組織の所属・ロールと全体管理者ロールは変更できない。最後の組織管理者の保護も適用する。 |
| O-16　承認権限 | 組織に属さない登録申請の承認は全体管理者に限る。 | TEN-001/AC-011、TEN-002/AC-050。自組織への招待と、全体の登録申請の承認を区別する。組織管理者に全体のユーザー管理権限を与えない。2026-12-23 の本人決定 K-07（即時の自己登録）で登録申請と承認がなくなり、この行の対象はなくなった（[差分案](../docs/gui-refresh/instant-registration-spec-diff.md)）。 |

**未所属の前提**（TEN-001/AC-022、TEN-002/AC-029・056〜058）　[2026-12-13の決定K-01](https://github.com/akiojin/llmlb/issues/947#issuecomment-7657176749)では、所属0件は一般利用不可の管理状態で、全体管理者が確認・割当を管理する。通常の所属追加は本人の受諾が条件（IV-21）。登録申請と承認は、2026-12-23 の本人決定 K-07 で即時の自己登録に置き換えた。自己登録しただけのアカウントは所属0件で、推論・キー・組織の作成・組織のデータに届かない（[差分案](../docs/gui-refresh/instant-registration-spec-diff.md)）。所属0件の全体管理者は管理権を維持する。[現行のAC-005](SPEC-30cb8020/spec.md)は最後の全体管理者の保護を扱う。各組織の最後の管理者も独立して保護する。

組織管理者による招待と既存アカウントの受諾はK-05・06、組織のアーカイブはK-04に従う。[TEN監査](../docs/business-architecture/ten-spec-audit.md#owner-20261216)に本人決定と旧案の差を記した。

<a id="review-decisions"></a>

## 相互レビュー統合結果（正本）

2026-12-14統合、2026-12-16更新。**設計上の判断はこの節を正本とする。** [Codex席の第3ラウンド](../docs/business-architecture/spec-review-round-3.md)（`d5861325`）とClaude席の第3ラウンド（`work/gui-refresh-claude` の `09b3a15f:docs/business-architecture/review-round-3.md` §2・§3）を統合し、オーナー決定を反映した。各席の報告は比較経緯として残す。現行6仕様は実装の観測記録として維持する。

**2026-12-16時点で28件中13件が確定し、15件に判断が残る。** 推奨で確定した10件に、[O-16](#org-decisions)と本人が選んだ[O-04・O-08](#owner-20261216)を加えた。T-2の補足2点は重ねて数えない。運用条件の詳細や本文の作成待ちは方式の再選定に含めない。

| 統合時の区分 | 統合時の件数 | 現在の扱い |
| --- | ---: | --- |
| 推奨で確定 | 10 | 10件とも確定済み。追加承認は不要。 |
| 実測後に確定 | 3 | O-01・O-03・O-15をM2の計測計画に入れ、結果を基に方式や閾値を選ぶ。 |
| 関係者への確認が必要 | 13 | O-16は確定済み。残る12件について契約・値・期限・手順を確認する。 |
| インタビュー必須 | 2 | O-04・O-08とも2026-12-16に本人決定。残り0件。 |

Codex席の26件（O-01〜O-22、U-01・U-02、P-01・P-02）に、旧表の外で追っていた**Q-10（監視間隔）とQ-13（管理監査）を追加**した。共通26件のうちO-03は実測、O-08は統合時点でインタビュー、U-01は営業確認が決め手のため、Claude席の区分に揃えた。[現行のQ番号](#observed-questions)は論点の出典を示す。複数所属と #1005 の既決事項は再集計しない。

<a id="owner-20261216"></a>

### 2026-12-16 本人決定と本文化の状況

[決定材料と本人回答](../docs/interviews/decision-materials.md)から旧案・採用範囲・検証条件を引ける。既存の将来仕様には本文と合否条件を反映した。2026-12-17にAVL-001とAUD-001の第1版を作成した。2026-12-19にSEC-002・DATA-001の第1版（`a848c35a`）を取り込み、[判断材料](../docs/interviews/security-data.md)の2件を第2版（`1666dfcf`）に反映した。同日の第3版で確認レビュー§12を受け、顧客画面の経路と社内の端末保存方針を関係者確認に戻した。2026-12-21の本人指示により、Claude席の第4版（`3e47ced2`、§13反映済み）を取り込んだ。2026-12-22に両仕様を第5版（`2c305ee3`、N-03・04・09）に更新し、[AVL-001](SPEC-4c669dbd/spec.md) 第3版 FR-003・AC-005にも復元後の照合条件を反映した。SEC-002・DATA-001の未決定はQ-DA1-07を含め各7問、計14問。

| 決定 | 反映済み | 決定済み・本文化待ち |
| --- | --- | --- |
| O-04 | [AVL-001](SPEC-4c669dbd/spec.md) AC-003〜008。SQLite単体での復旧と可用性要件引き上げ時のPostgreSQL移行。AC-001・002は切替構成で適用。AC-009は接続の存否で分け、AC-010で監査の欠測を確認 | なし |
| O-08 | [SEC-002](SPEC-78a7e115/spec.md) FR-001〜008（VPN経由の顧客TLSはllmlb自身で終端）と[DATA-001](SPEC-de1fe3e3/spec.md) FR-001〜003（外部転送との境界） | なし |
| T-2 本番キー | [TEN-001](SPEC-33142d58/spec.md) AC-023〜025、[TEN-002](SPEC-46feb631/spec.md) AC-050〜053、[UI-003](SPEC-b0453ec1/spec.md) AC-054〜056、[AUD-001](SPEC-a826b293/spec.md) AC-001・009 | なし |
| T-2 監査ID | TEN-001 FR-019・AC-026、UI-003 FR-034・AC-057、[AUD-001](SPEC-a826b293/spec.md) AC-008・013、[AVL-001](SPEC-4c669dbd/spec.md) AC-003・006。無期限保持と移管・復元後の照合 | なし |

<a id="debate-decisions"></a>

### 両席の議論結果（2026-12-16）

[第2ラウンドの回答と根拠](../docs/business-architecture/debate-undecided/round-2-codex.md)。次の5件は第1ラウンドで両席の推奨が一致し、本人の確定ルールを適用した。上の本人決定4件や統合時の28件には重複加算しない。

| 論点 | 状態 | 採用した条件 | 対応する本文 |
| --- | --- | --- | --- |
| IV-04 | 推奨で確定 | システムから宛先への直接メールに限定。管理者に受諾リンクを渡さず、受付時は作成した事実だけを示す。 | [TEN-002](SPEC-46feb631/spec.md) FR-042・AC-054〜055、[UI-001](SPEC-5165f92f/spec.md) AC-029、[UI-003](SPEC-b0453ec1/spec.md) AC-058 |
| IV-21 | 推奨で確定 | 全体管理者による通常の所属追加にも本人受諾が必要。作成・復元時の管理者指定と移行での既存所属引継ぎは即時。 | TEN-002 FR-041・AC-056〜058、UI-003 AC-059、[TEN-001](SPEC-33142d58/spec.md) FR-003 |
| UL-20 | 推奨で確定 | 組織管理者には上限が待機可能数を保証しないことを常時説明し、全体の混み具合に応じた警告は出さない。 | [UI-002](SPEC-e85ab89a/spec.md) AC-033、UI-003 AC-062 |
| UL-21 | 推奨で確定 | 同じキュー設定項目の競合は後の保存を全件拒否。最新値で再確認する。別項目の保存は両立する。 | [ALC-002](SPEC-2fb5b95e/spec.md) FR-023・AC-034〜036、UI-003 AC-063〜065 |
| Q-U3-03（UL-16） | 推奨で確定 | 全体管理者が組織名を入力し、対象の現在の名前と一致した場合に限りアーカイブを確定する。 | TEN-002 AC-059、UI-003 AC-060・061 |

**UL-22　本人決定・英語（2026-12-16 19:41）。** 両席とも推奨なし。本人決定により製品の画面は英語とし、日本語モックは変更しない。[決定記録 第4章](../docs/interviews/decision-materials.md#ul-22)と[UI-001](SPEC-5165f92f/spec.md) FR-011・AC-030を参照。TM-06は[第2ラウンドでの同意](#assessment-sources)として区別した。

### 未決定項目の最終表（28件）

Kは組織の同時実行枠の上限を表す。右端には確定済みの行では判断の根拠、残る行では確定に必要な情報と確認先を記す。個別の合意条件は[対立4点の最終状態](#review-agreements)にまとめた。

| ID | 論点（現行Q） | 区分・更新後の状態 | 決定または推奨の内容 | 確定の根拠または決め手 |
| --- | --- | --- | --- | --- |
| O-01 | ノード容量と選択方式（Q-05） | 実測後に確定 | 容量で混雑を判定し、通常はTPS ÷（実行中＋1）で順位を付ける。即時選択は最も空いた許可先を優先し、未計測先にも観測機会を設ける。 | 異種GPU・入力長・API別に待ち時間、完了率、未計測先への配分を比較する。 |
| O-02 | CCS優先と公平性（Q-04） | 関係者への確認が必要 | 保証分と余剰を分け、長時間占有時は次回の余剰付与だけを遅らせる。#1005 の組織間の巡回順を維持する。 | CCS開発責任者と営業がO-06の予約量と併せて優先規則を確認する。 |
| O-03 | 上流の混雑が続くときの接続保持（Q-01） | 実測後に確定 | 無期限の組織枠待ちと上流混雑を分ける。混雑だけを理由に再試行を固定回数で打ち切らない。出力開始後や結果不明時は自動再送しない。 | 基盤担当が主要SDKとVPN機器のタイムアウト、接続維持信号の互換性を実測する。 |
| O-04 | DBと可用性 | **確定（本人決定）** | 単一バイナリの配布と運用の単純さを優先し、SQLite単体を維持する。可用性の要件が上がった時点でPostgreSQLへ移行する。 | 2026-12-16。外販開始だけを切替条件にしない。[2026-12-18の本人決定](../docs/interviews/decision-materials.md#audit-loss)で、単体障害時の直近の監査記録の損失ゼロは努力目標とした。稼働率、復旧時間、許容損失、認可停止の許容時間は運用条件として別途詰める（[AVL-001](SPEC-4c669dbd/spec.md) Q-AV1-01〜05）。 |
| O-05 | 契約枠の単位と値（Q-03） | 関係者への確認が必要 | 論理要求1件を1枠とし、ストリームは終端まで保持する。逐次再試行は同じ枠を使い、接続数は別に計測する。 | 商品責任者と容量担当がプラン・プール別のKとモデル別の重みを決める。 |
| O-06 | CCSの社内最低枠（Q-04） | 関係者への確認が必要 | O-02の配分規則を共通に使い、CCSの予約量だけを別に設定する。 | CCS開発責任者と営業が障害時にも確保する最低枠を決める。 |
| O-07 | Kを超える一時実行 | 推奨で確定 | 当面、余剰があってもKを超える追加実行を認めない。 | 実行中と予約の合計で判定すれば、同時実行上限と販売可能な容量の前提を揃えられる。 |
| O-08 | VPN・TLSの終端 | **確定（本人決定）** | llmlb自身でTLSを終端する。中継点での復号は採らない。推論URLは1つにし、管理経路を分離する。送信元IPだけで顧客を決めず、接続元の顧客識別とキー帰属の矛盾は拒否する。 | 2026-12-16の本人決定（記録は `051e1f8f:docs/interviews/decision-materials.md`）。本文は[SEC-002](SPEC-78a7e115/spec.md)とクラウド転送の境界の[DATA-001](SPEC-de1fe3e3/spec.md)。VPNの終端場所、顧客の識別方法、重複アドレス、mTLS、証明書、顧客画面への経路は両本文の未決定に残した。2026-12-19の追加（O-08の決定ではない。本人の指示で採用、記録は `0016257f:docs/interviews/usage-log.md`）: 顧客画面の本人受諾・自組織の操作・経路分離は利用開始に必須。根拠はO-16、T-2、IV-04・21で、本文は[SEC-002](SPEC-78a7e115/spec.md) FR-009〜011。経路は基盤・ネットワーク担当の確認待ち（SEC-002 Q-SE2-05）。 |
| O-09 | 専有先の満杯時の扱い（Q-04） | 関係者への確認が必要 | [ALC-004](SPEC-a662f643/spec.md) FR-004〜007・011・012、AC-001・002・005・006・009。2026-12-22の[本人決定](../docs/interviews/usage-log.md)によりQ-A4-01確定までは同じ組織に専有と共有を同時に許可しない。許可外には送らない。専有を組織専用の物理ノード集合とし、満杯でも専有内で待機・即時選択する案を推奨。全停止で稼働候補が0なら実障害。 | Q-A4-01。営業と顧客が物理専有か予約枠か、保証範囲、満杯時と障害時それぞれの他プール利用の可否と条件を確認する。 |
| O-10 | 認証強度（Q-08） | 関係者への確認が必要 | 再設定情報の通常ログ出力を止め、既存ログを棚卸しする。外部試験前に管理者の多要素認証、キーの期限・緊急失効を必須にする。 | 認証基盤担当が本人確認、引渡し、復旧、鍵保管、交換周期、試行制限を確認する。 |
| O-11 | 本文の保存（Q-02） | 関係者への確認が必要 | 既定では要求・応答本文を保存しない。例外は組織別に承認・監査し、保存した本文の閲覧は許可された全体管理者に限定する。 | 運用・データ責任者が社内調査の目的、保存期間、閲覧者と承認手順を決める。 |
| O-12 | #949 の月間上限 | 推奨で確定 | 月間量で受付を止めず、#949 は社内予算の参考表示と通知に限る。 | 定額プランの上限は同時実行枠であり、月間量による停止は提供条件と合わない。 |
| O-13 | クラウド転送（Q-02） | 関係者への確認が必要 | 本文保存とは独立に既定禁止とする。[別名](../llmlb/src/api/anthropic.rs#L778)、Messages、直接指定、再送、モデル一覧にも同じ許可条件を適用する。 | 事業責任者が外販での例外提供の有無と組織別の許可手続を決める。 |
| O-14 | 認可不能時（Q-07） | 推奨で確定 | 最新の認可を確認できない新規の管理操作・推論は実行せず、混雑と分けて記録する。別の認可元で最新性を保証できれば続行できる。受付済みは確定した帰属を維持する。 | 直前の判定を再利用すると、削除・所属解除直後の失効を保証できない。停止の許容時間はDB方式と別に定める。 |
| O-15 | 公平利用の判定 | 実測後に確定 | 長時間の枠占有率をM2から記録し、当初は観測に限る。競合時だけ次の余剰付与を調整する。 | M3の混在負荷で連続占有と他組織の待ち時間を照合し、運用・営業が適用と解除の閾値を決める。 |
| O-16 | 組織管理者への委任 | **確定（オーナー決定）** | 自組織に限りメンバー追加・新規招待・所属解除・組織ロール変更を許可する。他組織、全体管理者ロール、未所属申請の承認には権限を広げない。最後の組織管理者の解除・降格は禁止。 | [2026-12-14のオーナー決定](#org-decisions)で閲覧限定案を変更した。 |
| O-17 | 運用ロールとViewer（Q-09） | 推奨で確定 | Viewerには本文・LBログを返さない。社内監視専用ロールに本文・キーへのアクセスや設定変更を許さず、Viewerへ自動付与しない。メンバーの統計は本人分までとする。 | [現行の履歴APIの欠陥](SPEC-6d1e2454/spec.md)を踏まえ、画面とAPIの両方で監視に必要な情報に絞る。本文閲覧条件はO-11で扱う。 |
| O-18 | 運用者の検証用推論（Q-12） | 関係者への確認が必要 | 本人が所属するCCS検証用組織の通常のKを使い、子要求ごとに許可プール・枠・待機・台帳を適用する。顧客の枠は使わない。負荷試験・TPS測定の起動と結果参照は全体管理者に限る。 | 直接指定は[ALC-004 FR-004](SPEC-a662f643/spec.md)で全体管理者に限る暫定案。運用・顧客窓口が直接指定を許す役割と顧客専有先の保守試験の契約条件、承認者、使用枠を確認する。 |
| O-19 | 共有ランタイムの隔離 | 推奨で確定 | 隔離を実証していない構成は共有しない。版や設定が変われば再検証し、専有でも再割当前にデータの残存を確認する。 | 組織ごとの経路制御だけでは同じ実行環境に残る顧客データの分離を証明できない。外部提供者と外部URLの登録先で実証に必要な証拠は[ALC-004](SPEC-a662f643/spec.md) Q-A4-04で確認する。条件の確定と実証が済むまで共有しない。外部の再割当も残存なしの証拠を確認するまで認めない。暫定的に、外部URLも含め同じ提供者の別契約には同じ実行環境IDを割り当てる。提供者ごとに仮想ノードを1つとし、共有実証まで最大1組織に限る構成の採否はQ-A4-05で本人に確認する。 |
| O-20 | 外部監視基盤 | 関係者への確認が必要 | [既存のクラウド計測](../llmlb/src/cloud_metrics.rs#L51-L72)に合わせてPrometheus形式で出力し、キー名・要求IDを指標に含めない。 | 運用担当が監視製品、保存先・期間、通知先と当番体制を決める。 |
| O-21 | ブラウザでの会話保存（Q-11） | 推奨で確定 | 外部顧客の会話を端末に永続保存せず、再読込で復元しない。ログアウト・組織切替時に添付とシステム文も消去する。 | 同じ端末で旧組織の内容が再表示されるのを防ぐ。[現行の観測記録](SPEC-f9a001de/spec.md)にある #945 の保存・復元方針との差を明示する。O-21の確定範囲は外部顧客。社内はQ-11の社内分（[DATA-001](SPEC-de1fe3e3/spec.md) Q-DA1-05）の確定までの暫定として、同じく保存を禁止する。 |
| O-22 | 未帰属キーと履歴（Q-06） | 関係者への確認が必要 | 組織の境界を有効にした後は未帰属キーで新しい推論を始めない。継続利用は承認を得て社内の移行用組織に帰属させる。未帰属の旧履歴を遡って配賦しない。 | T-3の原則は合意済み。運用担当が保全版の導入実績、利用者の確認方法、移行日と承認者を確認する。 |
| U-01 | 組織管理者への基盤情報の表示（Q-12） | 関係者への確認が必要 | 要求結果と要求IDを示し、ノード名・URL・共有規模は隠す。専有台数も既定では表示しない。 | 営業が専有契約でノード台数を顧客に約束するかどうかを確認する。表示条件はT-1に従う。 |
| U-02 | 24時間の死活表示 | 推奨で確定 | [死活履歴](../llmlb/src/db/endpoints.rs#L566-L598)を観測時刻で24時間集計する。推論0件でも監視成功なら観測あり、監視0件なら欠測とする。 | [監視結果を既に保存している](../llmlb/src/health/endpoint_checker.rs#L381-L393)ため、推論量に依存せず状態を示せる。稼働時間やSLAの証明とは区別する。 |
| P-01 | 将来のSPECの正本と承認手順 | 関係者への確認が必要 | [Issue-first](../CLAUDE.md#L484-L495)に従い、承認した要件を `gwt-spec` Issueで管理し、ローカルには版・出典付きドラフトと索引を置く。 | オーナーが将来のSPECの承認手順を確認する。今回の判断記録の正本は本節。 |
| P-02 | SPECと下位IDの採番 | 推奨で確定 | 現行仕様は版とコミットを固定して引用し、将来仕様への一対一の改番は行わない。将来は領域IDを使い、本文執筆時に下位IDを3桁に0埋めする。欠番は再利用しない。 | [版ごとの対応例](../docs/business-architecture/spec-review-round-3.md#id-policy)のとおり、同じ番号でも版により意味が異なるため、出典と意味を照合する（T-4）。 |
| Q-10 | 監視間隔 | 推奨で確定 | 登録・更新APIと画面の設定範囲を10〜300秒に揃え、ノード別の値で巡回する。既存の範囲外値を棚卸しし、補正を通知する。 | [登録時の制約](../llmlb/src/api/endpoints.rs#L553-L559)と[画面・更新時の差](SPEC-6d1e2454/spec.md)を解消する。OPS-002/AC-02で最大台数時の巡回も検証する。 |
| Q-13 | 管理監査の前後値と記録不能時 | 推奨で確定 | 組織・所属・ロール・キー・K・プール・キュー・本文保存方針の変更は、秘密を除く前後値の監査と同時に確定する。監査を書けなければ変更しない。 | [現行のHTTPアクセス記録](SPEC-f8f85227/spec.md)だけでは変更内容を復元できない。[AUD-001/AC-001](SPEC-a826b293/spec.md)で管理監査と変更の一体性を検証する。 |

<a id="review-agreements"></a>

### 対立4点の最終状態

T番号は上表の判断条件を補足する。T-2のオーナー判断2点を含め、28件に重ねて数えない。

| ID | 最終状態 | 合意内容と残る判断 |
| --- | --- | --- |
| T-1 | 合意 | **専有契約でノード台数を顧客に約束するかどうか**を営業が確認する（U-01）。約束する場合だけ、自組織の専有プール全体の総数・稼働数を匿名で組織管理者に示す。確認前と約束しない場合は台数を表示しない。 |
| T-2 | **合意・本人決定済み** | 発行者の委任権と利用者の推論権を分離する。2026-12-16にキー区分別の停止条件と削除済みIDの無期限保持が確定した（Q-07・Q-14）。 |
| T-3 | 合意 | **組織の境界を有効にした後**は、社内利用も含め未帰属キーで新しい推論を開始しない。有効化前に棚卸し・利用者確認・交換を行い、継続分は承認を得て権限・K・許可プールを明示した社内の移行用組織へ帰属させる（O-22、TEN-002/FR-027・AC-028）。 |
| T-4 | 合意 | 骨子では2桁を維持し、本文執筆時に番号の値を保って下位IDを3桁に0埋めする（例 `AC-20` → `AC-020`）。版付きの対応表を残し、欠番は再利用しない。#947 からTEN-002に引き継がなかったAC-001・003・010に加え、O-16で意味が変わったAC-002、工程のAC-015・016も欠番とする（P-02）。 |

#### T-2　発行者・利用者の変更と監査

[現行の外部キー制約](../llmlb/migrations/001_init.sql#L24-L31)では発行者の削除でキーも消える。将来仕様は利用権・停止と履歴を分ける。2026-12-16の本人決定（A＋B）は次の2区分を併用する。

- **個人キー**　発行者アカウントを無効化・削除した時点で即時停止する。別の人が利用していても、次の要求から拒否する。単なる降格や一組織の所属解除は無効化と区別する。
- **組織共有キー**　発行者だけの無効化で一括停止しない。自組織の組織管理者が一覧・停止できる。発行権は全体管理者に限る。停止後の新規要求は通さない。

管理操作は発行時の許可と発行者の現在の委任権の共通部分だけを認める。推論はキー・利用者・帰属組織・所属・推論権のすべてが有効な場合に限る。利用者本人の無効化・削除時は本人のJWTと本人利用の全キーを拒否する。組織のアーカイブ時は両区分とも失効する（K-04）。

**管理監査とHTTPアクセス記録の両方で、削除済みアカウントIDと事象の対応を無期限に残す。** [2026-12-18 10:50の本人決定](../docs/interviews/decision-materials.md#audit-access)でアクセス記録への適用を明示した。 [同日の保全方針](../docs/interviews/decision-materials.md#audit-loss)により、障害時は直近の記録が欠け得る。復元点までの保存分は一致を求め、欠落と未検証を区別する。90日匿名化案は不採用。[現行の別DBへの移管](SPEC-f8f85227/spec.md)と保持期限を区別する。表示名・使用履歴・推論本文の無期限保持を意味しない。無期限に残す対応の読出しは監査・完全性検証に限る。SQLite単体では履歴・出力・集計からの読出しや結合をコード上で防ぎ、変更ごとの静的検査と実行試験で確認する（2026-12-22、[本人の常設ルール](../docs/interviews/decision-materials.md#abyssal)に基づくアビサル判断でAH-01採用確定。[AY-01の判定](../docs/interviews/decision-materials.md#ay-01)により、監査担当の合意は採用要件に含めず、監査責任者による検査規則の共同整備は維持する）。PostgreSQL移行後はDBロールでも制限する。Q-AU1-04で決めるのは運用上の権限分担である。復元手順案では、主媒体から独立した通常先か承認済みの代替先に開始記録を保存してから復元する。両方が停止すると復元開始が遅れるため、停止許容時間と手順はQ-AV1-04で本人に確認する。終了記録の追記待ちは照合済み範囲の部分再開に限る。両保管先の復元記録の矛盾は改変の疑いとし、当該復元の実施者・承認者による解決の確認・追記を禁じる。監査責任者または開始記録の初回永続化時に登録済みで確認時も有効な独立の代行確認者による確認と正当な追記が済むまで全体再開と復元による欠測の判定を保留する。権限失効後の確認は無効とし、別の適格者が再確認する。保留解除には解除日（判定を記録した日）を必ず残す。完全性を確認した復元記録で説明できない末尾の不一致は改変の疑いとする（[AVL-001](SPEC-4c669dbd/spec.md) FR-009、[AUD-001](SPEC-a826b293/spec.md) FR-014）。

<a id="observed-questions"></a>

## 第3版の「未決定」14問と現在の判断

「第3版の設問」は現行6仕様の作成時に記録した原文。右の2列は2026-12-16時点の[統合結果](#review-decisions)と[合意条件](#review-agreements)による注記。確定した範囲と、今後の判断・検証を分けた。草案で具体化した値や条件には確認待ちのものもある。

| ID | 担当仕様 | 第3版の設問 | 現在の判断 | 残る確認・検証 |
| --- | --- | --- | --- | --- |
| Q-01 | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | 全候補の混雑拒否が続くとき、未実行と判断する条件と接続維持の限界をどう定めるか。 | O-03は実測後に確定 | 未実行の判定、SDK・VPNで接続を維持できる時間と方法を実測する。 |
| Q-02 | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | 本文の保存を例外的に認める承認者と保持期限は何か。別に、クラウド転送を提供する組織と許可手続をどう決めるか。 | O-11・O-13は関係者確認待ち | 本文保存の例外承認者・閲覧者・保持期限と、クラウド転送の対象・許可手続を別々に決める。 |
| Q-03 | [SPEC-93f145d3](SPEC-93f145d3/spec.md) | 論理要求単位の同時実行を前提に、プランごとの枠数Kとモデル別の重みをどう決めるか。 | O-07でKを超える一時実行を認めないことが確定 | O-05の契約枠の単位、プラン別のKとモデル別の重みは確認待ち。 |
| Q-04 | [SPEC-93f145d3](SPEC-93f145d3/spec.md) | 専有・共有の許可範囲、CCS優先と公平利用をどの容量に適用するか。 | #1005の組織間の巡回順を維持 | O-02・06・09で優先規則、社内最低枠と専有先の保証範囲を確認する。O-15の公平利用の閾値は実測する。 |
| Q-05 | [SPEC-93f145d3](SPEC-93f145d3/spec.md) | ノードごとの実効容量と混雑の基準を何で測り、異種ノードの通常選択と即時選択をどう比較するか。 | O-01は実測後に確定 | 異種ノードの待ち時間・完了率・未計測先への配分を通常選択と即時選択で比較する。 |
| Q-06 | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 組織情報を持たない現行アカウントとシステムロール、未帰属キー、過去の利用記録を、誰がいつどの根拠で移行するか。 | **一部確定**。K-01で複数所属を採用。組織の境界を有効にした後は未帰属キーで新規推論を開始しない（T-3）。 | O-22で移行元、利用者の確認方法、移行日・承認者を確認する。TEN-002/FR-027は移行案。 |
| Q-07 | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 認可情報の取得不能時、新規推論に直前の判定の再利用を認めるか。発行者と利用者が異なるキーは両者のどの権限で制限するか。 | **確定**。最新の認可を要し（O-14）、管理の委任権と推論権を分離する。個人キーは発行者無効化で即時停止、組織共有キーは組織側で一覧・停止（T-2）。 | 認可停止の許容時間と移行時の既存キーの区分確認（TEN-001/Q-T1-04）を別に扱う。 |
| Q-08 | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 再設定情報の本人への引渡し、既存ログの保護、管理者の本人確認に何を要求するか。 | O-10は関係者確認待ち。TEN-001の再設定・多要素認証の条件は草案に記載 | 本人確認と再設定情報の引渡し・復旧、既存ログの保護を認証基盤担当に確認する。 |
| Q-09 | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | Viewerに許す履歴・ログ・統計の閲覧範囲と本文へのアクセスをどう定めるか。 | **一部確定**。O-17でViewerに本文・LBログを返さず、メンバーの統計は本人分に限る。監視ロールは自動付与しない | O-11で本文保存の例外と閲覧者を確認する。旧Viewerの移行先はTEN-001/FR-002で照合する。 |
| Q-10 | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 画面と登録・更新APIの監視間隔を統一する際、既存の範囲外の値をどう移行し、ノード別巡回の負荷をどう検証するか。 | **確定**。Q-10で画面・登録・更新を10〜300秒に統一。範囲外の既存値を調べて補正を通知し、ノード別に巡回 | OPS-002で最大台数時の負荷を検証する。 |
| Q-11 | [SPEC-f9a001de](SPEC-f9a001de/spec.md) | LBの会話をブラウザに保存するか。保存する場合、本文・添付の保持とログアウト時の消去をどう扱うか。 | **外部顧客分は確定、社内は関係者確認**。O-21で会話を端末に永続保存せず、再読込で復元しない。ログアウト・組織切替時には添付とシステム文も消去。社内はQ-DA1-05の確定までの暫定として、保存・復元を有効にしない | 社内利用への適用範囲はO-21の決定に含まれない。データ責任者が #945 の保存・復元を社内でも採らない案を確認する。保存禁止のための本人属性は追加しない（[DATA-001](SPEC-de1fe3e3/spec.md) Q-DA1-05）。 |
| Q-12 | [SPEC-f9a001de](SPEC-f9a001de/spec.md) | 直接指定・負荷試験・TPSベンチマークの起動と結果参照を誰に許し、内部の検証枠と顧客専有先の検証条件をどう定めるか。 | 試験権限は確認待ち。直接指定の暫定案と拒否試験は[ALC-004 FR-004・AC-001](SPEC-a662f643/spec.md)に記載。専有台数の表示は契約で台数を約束した場合に限り、匿名集計で行う（T-1）。 | O-18の試験権限・使用枠・顧客専有先の条件と、U-01の契約上の台数保証を確認する。 |
| Q-13 | [SPEC-f8f85227](SPEC-f8f85227/spec.md) | どの操作について変更前後を必須にし、記録不能時に処理を成立させるか。 | **確定**。Q-13で組織・所属・ロール・キー・K・プール・キュー・本文保存方針の変更は秘密を除いた前後値の監査と同時に確定。記録不能なら変更しない | [AUD-001](SPEC-a826b293/spec.md) AC-001で変更と監査の一体性を検証する。 |
| Q-14 | [SPEC-f8f85227](SPEC-f8f85227/spec.md) | 監査とアーカイブの最終保持期限、完全性を証明する対象、検証権限をどう定めるか。 | **一部確定**。管理監査・HTTPアクセス記録とも削除済みアカウントIDと事象の対応を無期限保持する（T-2、TEN-001/Q-T1-01）。 | 推論アクセスの時刻・経路・結果などを無期限に残す範囲、その他の項目の保持期間、独立保管、完全性検証の対象と権限は別に決める（[AUD-001](SPEC-a826b293/spec.md) Q-AU1-01〜04）。表示名・使用履歴の保持はTEN-001/Q-T1-03と合わせて判断する。 |

<a id="spec-map"></a>

## コード → SPEC 対応表

ファイル名で検索し、左列のディレクトリを確認して仕様IDを開く。例えば `llmlb/src/api/proxy.rs` の再試行は [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、待機条件は [SPEC-93f145d3](SPEC-93f145d3/spec.md) にある。各仕様の「対象コード」からもこの表へ戻れる。

- **一部** は同じファイル内に仕様で扱わない挙動がある。**関連** は共通部品・型・テスト・移行履歴等を、参照先の機能に結び付けたもの。IDの有無だけでファイル中の全機能やテストの網羅性を判断しない。
- **未仕様** は現行6件と将来13件のいずれにも対応する記述がないファイル。実装済みの機能、過去のコード、開発用の設定を含む。右端の列に対象や理由を記した。外部のIssueや過去のSPECの有無とは区別する。

### 検査と登録手順

リポジトリのルートで Node.js を使う。追加パッケージは不要。引数なしで全件検査する。ファイルまたはディレクトリを指定すると、その範囲の仕様IDか「未仕様」と理由を表示する。

```sh
node scripts/checks/check-spec-map.mjs
node scripts/checks/check-spec-map.mjs llmlb/src/api/proxy.rs
node scripts/checks/check-spec-map.mjs llmlb/src/web/dashboard/src/pages
```

[検証スクリプト](../scripts/checks/check-spec-map.mjs)は作業ツリーから未追跡ファイルを含めて次を列挙する。ディレクトリは配下のファイルで検査するため、新しい階層も既存の階層への追加も検出できる。

「仕様」欄には本文がこのブランチにある固定ID（`SPEC-` と16進8桁）を記す。領域IDを入れると `INVALID_ROW`、取込前の仕様IDを入れると `MISSING_SPEC` になる。[将来仕様の一覧](#ten-index)にある13件も登録済み。

第3版の基準では486パス中458件に現行仕様への参照があり、28件が未仕様だった。AVL-001の追加で `llmlb/src/lock/` の2件が将来仕様に対応し、現行・将来を合わせると460件に参照があり、未仕様は26件。第2版の未仕様68件のうち40件に観測範囲または関連テストを追加した。内訳と将来仕様の対応は[第2ラウンドの文書](../docs/business-architecture/spec-review-round-2.md)に示す。廃止説明だけの `llmlb/src/api/health.rs` は削除候補として未仕様に残す。

- `llmlb/src/` 以下の Rust、TypeScript・JavaScript（JSX、TSX、モジュール形式、型宣言を含む）、HTML、CSS。ソース内のテストも含める。依存物の `node_modules/` と生成済みの `llmlb/src/web/static/` を除く。
- `llmlb/build.rs` と `llmlb/migrations/` 以下のSQL。別ツリーの統合・E2Eテスト、ベンチ用プログラム、画像、パッケージ定義は本体モジュールの集計外。既存テストの例は冒頭の仕様一覧を参照。

1. **新しいモジュールを追加したら同じ変更で対応表へ登録する。** 表の開始・終了コメント内に、リポジトリ相対のディレクトリ、直下のファイル名、仕様IDの相対リンク、範囲を記す。ディレクトリとファイル名はバッククォートで囲む。複数のファイル名やIDは読点「、」で区切り、1パスにつき1行にまとめる。ワイルドカードは使わない。
2. 仕様がなければ仕様列に「未仕様」と書き、理由を添える。仕様化時にリンクへ差し替える。改名・移動・削除時は表と本文の根拠リンクを一緒に直す。新しい言語やソースルートを導入するときは検査対象も見直す。
3. 検査を実行し、警告の種別とパスを確認する。結果は警告のみで、検出によって終了コードを失敗にしない。CIへの組み込みは行っていない。既存ファイル内だけの挙動変更やリンク先の意味の妥当性はレビューで確認する。
4. `MISSING_REFERENCE` はSPEC本文からソースへのパスを照合する。READMEのテスト名、行番号、同じ行での処理内容の変更は検査しない。改版時はテストの名前に加え `git diff b2b0dff7 HEAD -- llmlb` で根拠箇所を見直す。

| 警告 | 確認すること |
| --- | --- |
| `UNREGISTERED` | ソースにあるファイルが表にない。新規追加や移動先を登録する |
| `NO_SPEC` | 表に登録済みで対応SPECがない。理由と仕様化の要否を確認する |
| `MISSING_PATH` | 表のパスが消失したか、検査範囲外にある |
| `MISSING_SPEC` | 参照した仕様IDの `spec.md` がない |
| `MISSING_REFERENCE`、`UNMAPPED_REFERENCE` | SPEC本文のコードリンクの対象がないか、表からそのSPECに戻れない |
| `DUPLICATE`、`INVALID_TABLE`、`INVALID_ROW` | パス重複、表の区切り、行やリンクの書式を確認する |
| `NO_MATCH` | 逆引きで指定したパスが表にない |

<!-- spec-map:start -->

### Rust 本体と起動

| ディレクトリ | ファイル | 仕様 | 範囲・未仕様の理由 |
| --- | --- | --- | --- |
| `llmlb` | `build.rs` | 未仕様 | ビルド時の処理は6仕様の範囲外 |
| `llmlb/src` | `main.rs`、`server.rs`、`shutdown.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-4c669dbd](SPEC-4c669dbd/spec.md)、[SPEC-78a7e115](SPEC-78a7e115/spec.md) | 一部。初期化後の待受、ポート再試行、通常終了の条件。顧客の推論入口のTLS終端（SEC-002） |
| `llmlb/src` | `bootstrap.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-4c669dbd](SPEC-4c669dbd/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md)、[SPEC-a662f643](SPEC-a662f643/spec.md) | 一部。SQLite・死活監視・アカウント・署名秘密・監査の初期化。切替前の複製へのDB移行（ALC-004） |
| `llmlb/src` | `config.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | 一部。埋め込みモデルの既定値。設定全般は未記載 |
| `llmlb/src` | `lib.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | 関連。AppStateの負荷・認証・画面イベント・監査の共有状態 |
| `llmlb/src` | `cloud_metrics.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | クラウド計測、日別記録と外部出力 |
| `llmlb/src` | `inference_gate.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md) | 更新中の受付停止と処理中の要求 |
| `llmlb/src` | `jwt_secret.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 署名秘密の優先順、生成・保存、Unix権限 |
| `llmlb/src` | `logging.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。認証関連の出力とSystemのログ。保管運用は未記載 |
| `llmlb/src/cli` | `args.rs`、`mod.rs`、`serve.rs`、`status.rs`、`stop.rs` | 未仕様 | CLIの入力・起動・状態照会・停止 |
| `llmlb/src/cli` | `assistant.rs`、`internal.rs` | 未仕様 | assistantコマンドと自己更新用の内部コマンド |
| `llmlb/src/gui` | `mod.rs`、`tray.rs` | 未仕様 | デスクトップのトレイ操作 |
| `llmlb/src/lock` | `mod.rs`、`server_lock.rs` | [SPEC-4c669dbd](SPEC-4c669dbd/spec.md) | 一部。同一ホスト・ポートの多重起動防止。別ホストの旧系は隔離できない |
| `llmlb/src/common` | `auth.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md)、[SPEC-46feb631](SPEC-46feb631/spec.md) | ロール・権限・認証情報 |
| `llmlb/src/common` | `config.rs` | 未仕様 | サーバー等の共通構成定義 |
| `llmlb/src/common` | `error.rs`、`mod.rs`、`protocol.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。共通エラー・要求履歴・統計の型 |
| `llmlb/src/common` | `ip.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。推論履歴に使う送信元IPの正規化 |
| `llmlb/src/common` | `log.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。ログ表示用データ |
| `llmlb/src/common/protocol` | `tests.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。プロトコルのテスト |
| `llmlb/src/types` | `endpoint.rs`、`health.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-9fea2aaa](SPEC-9fea2aaa/spec.md) | 状態と候補判定・表示 |
| `llmlb/src/types` | `media.rs`、`mod.rs`、`model.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。モデル能力とメディアの型 |
| `llmlb/src/types/endpoint` | `tests.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。接続先の型のテスト |

### Rust のルートと API

| ディレクトリ | ファイル | 仕様 | 範囲・未仕様の理由 |
| --- | --- | --- | --- |
| `llmlb/src/api` | `mod.rs`、`router.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-78a7e115](SPEC-78a7e115/spec.md) | 一部。推論経路と全体の監査層。推論・顧客画面・管理面の経路の分離（SEC-002） |
| `llmlb/src/api/router` | `auth.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md) | 認証・アカウント・キー |
| `llmlb/src/api/router` | `dashboard.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | 一部。画面・履歴閲覧・LB試行・TPSベンチマーク・監査 |
| `llmlb/src/api/router` | `endpoints.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-a662f643](SPEC-a662f643/spec.md) | 一部。接続先管理・直接試行。上流ログや個別モデル情報は入口の権限を記録。直接指定の拒否と接続先の公開範囲（ALC-004） |
| `llmlb/src/api/router` | `inference.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-46feb631](SPEC-46feb631/spec.md) | 推論経路・キー権限・受付制御 |
| `llmlb/src/api/router` | `metrics.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | クラウド計測と日別出力の権限・経路 |
| `llmlb/src/api/router` | `models.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-46feb631](SPEC-46feb631/spec.md) | 一部。登録・削除・同期用一覧・配布マニフェストの経路と権限 |
| `llmlb/src/api/router` | `system.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。更新画面からの操作。認証不要の版・状態照会の条件は未記載 |
| `llmlb/src/api/router` | `tests.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | 関連。認証・ルートのテスト |
| `llmlb/src/api` | `anthropic.rs`、`audio.rs`、`images.rs`、`proxy.rs`、`responses.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-0c7ba206](SPEC-0c7ba206/spec.md)、[SPEC-2fb5b95e](SPEC-2fb5b95e/spec.md)、[SPEC-9fea2aaa](SPEC-9fea2aaa/spec.md)、[SPEC-78a7e115](SPEC-78a7e115/spec.md)、[SPEC-de1fe3e3](SPEC-de1fe3e3/spec.md)、[SPEC-a662f643](SPEC-a662f643/spec.md) | 推論の転送・候補選択・待機経路の違い。転送ヘッダーの扱い（SEC-002）、クラウド転送の組織別許可（DATA-001）。経路別の許可先（ALC-004） |
| `llmlb/src/api` | `api_keys.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md)、[SPEC-46feb631](SPEC-46feb631/spec.md)、[SPEC-b0453ec1](SPEC-b0453ec1/spec.md) | 本人用キーの発行・管理 |
| `llmlb/src/api` | `auth.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md) | 認証・登録受付と申請通知の開始 |
| `llmlb/src/api` | `registration_requests.rs`、`users.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md)、[SPEC-46feb631](SPEC-46feb631/spec.md)、[SPEC-b0453ec1](SPEC-b0453ec1/spec.md) | 登録申請・ユーザー管理。登録申請は K-07 で廃止予定 |
| `llmlb/src/api` | `audit_log.rs` | [SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-b0453ec1](SPEC-b0453ec1/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | 監査の検索・統計・検証 |
| `llmlb/src/api` | `benchmarks.rs` | [SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-a662f643](SPEC-a662f643/spec.md) | 一部。サーバーのTPS測定の起動・参照権限、入力範囲、配分と標本。試験の子要求の許可先（ALC-004） |
| `llmlb/src/api` | `catalog.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。モデル追加時の検索。キャッシュ制御は未記載 |
| `llmlb/src/api` | `cloud_models.rs`、`cloud_proxy.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-de1fe3e3](SPEC-de1fe3e3/spec.md)、[SPEC-a662f643](SPEC-a662f643/spec.md) | 一部。クラウドモデルの列挙と転送。プロバイダー別の詳細は未記載。組織別の転送許可（DATA-001）。`cloud_proxy.rs` の外部送信先（ALC-004） |
| `llmlb/src/api` | `dashboard.rs`、`dashboard_ws.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。監視データと更新。イベント契約全般は未記載 |
| `llmlb/src/api` | `endpoints.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-a662f643](SPEC-a662f643/spec.md)、[SPEC-de1fe3e3](SPEC-de1fe3e3/spec.md) | 一部。接続先の管理・直接指定。直接指定の許可（ALC-004）。外部の URL を持つ登録先の扱い（DATA-001） |
| `llmlb/src/api` | `error.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-30cb8020](SPEC-30cb8020/spec.md) | 関連。APIエラーの応答 |
| `llmlb/src/api` | `health.rs` | 未仕様 | 廃止コメントのみ。削除候補。api/mod.rsのモジュール宣言と一緒に判断 |
| `llmlb/src/api` | `logs.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。SystemのLBログ。上流ログの取得は未記載 |
| `llmlb/src/api` | `model_name.rs`、`openai_util.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | モデル名の解決と転送時の補助処理 |
| `llmlb/src/api` | `models.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。公開一覧が参照する登録情報。登録・配布APIは未記載 |
| `llmlb/src/api` | `openai.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md) | 互換APIとブラウザー経由の試行 |
| `llmlb/src/api` | `system.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。更新の状態・予約・適用操作 |
| `llmlb/src/api/anthropic` | `convert.rs`、`streaming.rs`、`tests.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | Messagesの変換とストリーミング |
| `llmlb/src/api/dashboard` | `clients.rs`、`endpoint_stats.rs`、`model_catalog.rs`、`notifications.rs`、`overview.rs`、`settings.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-b0453ec1](SPEC-b0453ec1/spec.md)、[SPEC-2fb5b95e](SPEC-2fb5b95e/spec.md)、[SPEC-e85ab89a](SPEC-e85ab89a/spec.md) | 一部。監視・管理画面の取得と設定 |
| `llmlb/src/api/dashboard` | `tests.rs`、`token_stats.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。監視・管理画面の取得と設定 |
| `llmlb/src/api/dashboard` | `request_history.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-de1fe3e3](SPEC-de1fe3e3/spec.md) | 一部。Requestsの保存本文、一覧・詳細・JSONとCSV、LBの試行照合。Viewer・監視用ロールへ本文を返さない（DATA-001） |
| `llmlb/src/api/dashboard/tests` | `history_query.rs`、`ip_alert_threshold.rs`、`overview_stats.rs`、`stats_query.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。履歴・閾値・統計のテスト |
| `llmlb/src/api/endpoints` | `model_management.rs`、`tests.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。モデル配備・削除と接続先テスト。個別モデル情報の取得APIは未記載 |
| `llmlb/src/api/models` | `tests.rs` | 未仕様 | 登録・配布APIのテスト |
| `llmlb/src/api/models/tests` | `artifacts.rs`、`hf_client.rs`、`manifest.rs`、`model_name.rs`、`status_types.rs` | 未仕様 | 登録名・配布資材・マニフェスト・状態型のテスト |
| `llmlb/src/api/openai` | `catalog.rs`、`model_filter.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-a662f643](SPEC-a662f643/spec.md) | 一部。公開モデル一覧と絞り込み。モデル公開範囲（ALC-004） |
| `llmlb/src/api/openai` | `cloud.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-de1fe3e3](SPEC-de1fe3e3/spec.md)、[SPEC-a662f643](SPEC-a662f643/spec.md) | クラウドへの分岐。組織別の転送許可（DATA-001）。クラウド転送の許可先（ALC-004） |
| `llmlb/src/api/openai` | `proxy_post.rs`、`tests.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-0c7ba206](SPEC-0c7ba206/spec.md)、[SPEC-2fb5b95e](SPEC-2fb5b95e/spec.md)、[SPEC-a662f643](SPEC-a662f643/spec.md) | POSTの候補選択・転送とテスト。再試行先の制限（ALC-004） |
| `llmlb/src/api/openai/tests` | `client_ip.rs`、`cloud_prefix.rs`、`image_proxy.rs`、`list_models.rs`、`payload.rs`、`routing.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | 関連。推論APIのテスト |
| `llmlb/src/api/openai/tests` | `streaming_tps.rs`、`timeout_policy.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | 関連。推論APIのテスト |
| `llmlb/src/api/openai/tests` | `playground_images.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md) | 関連。Playgroundの画像要求のテスト |
| `llmlb/src/api/proxy/tests` | `cloud_streaming_timeouts.rs`、`stream_outcome.rs`、`streaming_timeouts.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | 関連。ストリーム終端と時間切れのテスト |

### Rust の配分・接続先・モデル

| ディレクトリ | ファイル | 仕様 | 範囲・未仕様の理由 |
| --- | --- | --- | --- |
| `llmlb/src/balancer` | `lease.rs`、`manager.rs`、`mod.rs`、`types.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-0c7ba206](SPEC-0c7ba206/spec.md)、[SPEC-2fb5b95e](SPEC-2fb5b95e/spec.md)、[SPEC-9fea2aaa](SPEC-9fea2aaa/spec.md)、[SPEC-4c669dbd](SPEC-4c669dbd/spec.md)、[SPEC-a662f643](SPEC-a662f643/spec.md) | 順位・待機・実行権の管理。許可候補と待機復帰（ALC-004） |
| `llmlb/src/balancer` | `activity.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 活動件数と表示 |
| `llmlb/src/balancer/manager` | `tests.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md) | 関連。負荷分散のテスト |
| `llmlb/src/balancer/manager/tests` | `history.rs`、`load_state.rs`、`model_tps.rs`、`request_activity.rs`、`request_lifecycle.rs`、`selection.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-4c669dbd](SPEC-4c669dbd/spec.md) | 関連。TPS・選択・実行の追跡と履歴のテスト |
| `llmlb/src/balancer/manager/tests` | `snapshots.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md) | 関連。TPS・選択・実行の追跡と履歴のテスト |
| `llmlb/src/registry` | `endpoints.rs`、`mod.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。接続先・失敗時の状態・同期 |
| `llmlb/src/registry` | `models.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。公開一覧のモデル情報。配布元の管理は未記載 |
| `llmlb/src/registry/endpoints` | `tests.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。接続先のテスト |
| `llmlb/src/registry/endpoints/tests` | `model_sync.rs`、`request_outcome.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。同期と推論結果のテスト |
| `llmlb/src/health` | `endpoint_checker.rs`、`mod.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。死活監視・復帰・観測履歴。24時間の表示用集計は含まない |
| `llmlb/src/detection` | `detect.rs`、`engines.rs`、`llama_cpp.rs`、`lm_studio.rs`、`mod.rs`、`models_response.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。登録時の種別検出。エンジン別の判定規則は未記載 |
| `llmlb/src/detection` | `ollama.rs`、`strata.rs`、`vllm.rs`、`xllm.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。登録時の種別検出。エンジン別の判定規則は未記載 |
| `llmlb/src/sync` | `capabilities.rs`、`mod.rs`、`model_sync.rs`、`parser.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。選択に使うモデル・能力と画面での同期 |
| `llmlb/src/system_info` | `fetch.rs`、`llamacpp.rs`、`mod.rs`、`xllm.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。デバイス情報表示 |
| `llmlb/src/models` | `mapping.rs`、`mod.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 正規名・モデル一覧・転送名の対応 |
| `llmlb/src/models/mapping` | `tests.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。モデル名のテスト |
| `llmlb/src/token` | `mod.rs`、`usage.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。推論使用量と集計の入力 |
| `llmlb/src/download` | `dispatch.rs`、`lm_studio.rs`、`mod.rs`、`ollama.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。モデル配備の依頼。エンジン別の完了条件は未記載 |
| `llmlb/src/delete` | `dispatch.rs`、`mod.rs`、`ollama.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。接続先モデルの削除操作 |
| `llmlb/src/xllm` | `download.rs`、`mod.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。xLLMへの配備依頼 |
| `llmlb/src/metadata` | `dispatch.rs`、`lm_studio.rs`、`mod.rs`、`ollama.rs`、`xllm.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。同期時のモデル情報。エンジンごとの取得規則は未記載 |

### Rust の認証・監査・永続化

| ディレクトリ | ファイル | 仕様 | 範囲・未仕様の理由 |
| --- | --- | --- | --- |
| `llmlb/src/auth` | `cookie.rs`、`email.rs`、`jwt.rs`、`middleware.rs`、`mod.rs`、`password.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md)、[SPEC-46feb631](SPEC-46feb631/spec.md)、[SPEC-4c669dbd](SPEC-4c669dbd/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | 本人確認・セッション・権限・パスワード |
| `llmlb/src/auth` | `bootstrap.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md) | 初回管理者の有無の判定と作成 |
| `llmlb/src/auth/middleware` | `tests.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 関連。認証・認可のテスト |
| `llmlb/src/audit` | `hash_chain.rs`、`middleware.rs`、`mod.rs`、`types.rs`、`writer.rs` | [SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md)、[SPEC-78a7e115](SPEC-78a7e115/spec.md) | 除外経路・記録・非同期書込・ハッシュ鎖。顧客の推論入口での送信元（SEC-002） |
| `llmlb/src/db` | `api_keys.rs`、`password_reset_tokens.rs`、`registration_requests.rs`、`users.rs` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md)、[SPEC-46feb631](SPEC-46feb631/spec.md)、[SPEC-4c669dbd](SPEC-4c669dbd/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | キー・再設定・登録申請・利用者。登録申請は K-07 で廃止予定 |
| `llmlb/src/db` | `audit_log.rs` | [SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | 監査の保存・検索 |
| `llmlb/src/db` | `cloud_metrics.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | プロバイダー別の日次集計・保持窓 |
| `llmlb/src/db` | `download_tasks.rs`、`endpoint_daily_stats.rs`、`settings.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-2fb5b95e](SPEC-2fb5b95e/spec.md)、[SPEC-4c669dbd](SPEC-4c669dbd/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | 一部。ダウンロード・接続先統計・画面設定 |
| `llmlb/src/db` | `endpoints.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 状態・負荷・一覧 |
| `llmlb/src/db` | `migrations.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-4c669dbd](SPEC-4c669dbd/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | 一部。SQLの適用と監査鎖の方式移行。旧チェックサム互換の詳細は未記載 |
| `llmlb/src/db` | `mod.rs`、`traits.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。履歴・ユーザー・接続先の永続化境界 |
| `llmlb/src/db` | `models.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。登録済みモデルの参照。登録情報の変更手順は未記載 |
| `llmlb/src/db` | `request_history.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-de1fe3e3](SPEC-de1fe3e3/spec.md) | 推論履歴の記録・表示。本文の保存とロールに応じた返却（DATA-001） |
| `llmlb/src/db/audit_log` | `archive.rs`、`batch_hash.rs`、`statistics.rs`、`tests.rs` | [SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-4c669dbd](SPEC-4c669dbd/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | 退避・検証・統計 |
| `llmlb/src/db/audit_log/tests` | `archive_pool.rs`、`archive_run.rs`、`batch_hashes.rs`、`client_ip_filter.rs`、`fts.rs`、`migration.rs` | [SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-4c669dbd](SPEC-4c669dbd/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | 関連。監査DBのテスト |
| `llmlb/src/db/audit_log/tests` | `query.rs`、`row_mapping.rs`、`token_statistics.rs`、`where_clause.rs` | [SPEC-f8f85227](SPEC-f8f85227/spec.md) | 関連。監査DBのテスト |
| `llmlb/src/db/endpoints` | `tests.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。接続先DBのテスト |
| `llmlb/src/db/request_history` | `clients.rs`、`statistics.rs`、`tests.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。TrafficとUsageの集計 |
| `llmlb/src/db/traits` | `tests.rs` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。リポジトリのテスト |

### Rust の通知・イベント・自己更新

| ディレクトリ | ファイル | 仕様 | 範囲・未仕様の理由 |
| --- | --- | --- | --- |
| `llmlb/src/events` | `bus.rs`、`mod.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。画面への変更通知 |
| `llmlb/src/notifications` | `config.rs`、`mod.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。宛先と送信設定・状態 |
| `llmlb/src/notifications` | `daily_digest.rs`、`digest.rs`、`mailer.rs`、`offline_alert.rs`、`registration.rs`、`schedule.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。日次・障害・登録通知の条件、本文、重複抑止と送信 |
| `llmlb/src/notifications` | `smtp.rs`、`template.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。メール本文の項目・URLの認証情報除去と送信条件 |
| `llmlb/src/update` | `dto.rs`、`history.rs`、`mod.rs`、`schedule.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。更新状態・履歴・予約の表示と操作 |
| `llmlb/src/update` | `apply.rs`、`manager.rs` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。更新確認と適用、受付停止、手動切戻し |
| `llmlb/src/update` | `cache.rs`、`check.rs`、`download.rs`、`file_replace.rs`、`github.rs`、`helper.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。更新の確認・取得・置換・再起動・復旧条件 |
| `llmlb/src/update` | `helper_log.rs`、`installer_preflight.rs`、`macos_installer.rs`、`notifier.rs`、`payload.rs`、`platform.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。配布物の選択と準備、OS別の適用条件、通知・補助ログ |
| `llmlb/src/update` | `tray.rs`、`windows_installer.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。更新のトレイ通知とWindowsインストーラーの実行 |
| `llmlb/src/update` | `tests.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。更新管理のテスト入口 |
| `llmlb/src/update/tests` | `manager_state.rs`、`scheduling.rs`、`state_serialization.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。状態・予約のテスト |
| `llmlb/src/update/tests` | `payload_download.rs`、`platform_assets.rs`、`restart_helper.rs`、`version.rs` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。取得・配布物選択・復旧・版判定のテスト |

### Dashboard の入口・画面と部品

| ディレクトリ | ファイル | 仕様 | 範囲・未仕様の理由 |
| --- | --- | --- | --- |
| `llmlb/src/web/dashboard` | `change-password.html`、`forgot-password.html`、`login.html`、`register.html`、`reset-password.html` | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 認証の独立した入口 |
| `llmlb/src/web/dashboard` | `index.html` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | Dashboard・Playground・監査の入口 |
| `llmlb/src/web/dashboard` | `vite.config.ts` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | 一部。認証を含む画面のビルド入口 |
| `llmlb/src/web/dashboard` | `eslint.config.js`、`postcss.config.js`、`tailwind.config.js`、`vitest.config.ts` | 未仕様 | 静的検査・スタイル生成・テストの設定 |
| `llmlb/src/web/dashboard/src` | `change-password.tsx`、`forgot-password.tsx`、`login.tsx`、`register.tsx`、`reset-password.tsx` | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 認証ページの描画 |
| `llmlb/src/web/dashboard/src` | `App.tsx`、`App.test.tsx`、`main.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-5165f92f](SPEC-5165f92f/spec.md) | 認証確認とハッシュによる画面選択 |
| `llmlb/src/web/dashboard/src` | `index.css` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | 関連。共通スタイル |
| `llmlb/src/web/dashboard/src` | `vite-env.d.ts` | 未仕様 | ビルド環境の型宣言 |
| `llmlb/src/web/dashboard/src/pages` | `ChangePassword.test.tsx`、`ChangePassword.tsx`、`ForgotPassword.tsx`、`Login.test.tsx`、`Login.tsx`、`Register.test.tsx` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md) | ログイン・登録・パスワード変更と再設定 |
| `llmlb/src/web/dashboard/src/pages` | `Register.tsx`、`ResetPassword.tsx` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md) | ログイン・登録・パスワード変更と再設定 |
| `llmlb/src/web/dashboard/src/pages` | `Dashboard.test.tsx`、`Dashboard.tsx`、`Dashboard.update-banner.test.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-e85ab89a](SPEC-e85ab89a/spec.md) | 概要・各タブ・管理モーダル・更新 |
| `llmlb/src/web/dashboard/src/pages` | `EndpointPlayground.test.tsx`、`EndpointPlayground.tsx`、`LoadBalancerPlayground.test.tsx`、`LoadBalancerPlayground.tsx` | [SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-e85ab89a](SPEC-e85ab89a/spec.md) | 指定先・LB経由の会話と負荷試験 |
| `llmlb/src/web/dashboard/src/pages` | `AuditLog.test.tsx`、`AuditLog.tsx` | [SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-b0453ec1](SPEC-b0453ec1/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | 監査一覧・検証 |
| `llmlb/src/web/dashboard/src/components` | `ManagementModals.test.ts` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。管理モーダルのテスト |
| `llmlb/src/web/dashboard/src/components/api-keys` | `ApiKeyModal.tsx` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md)、[SPEC-b0453ec1](SPEC-b0453ec1/spec.md) | キー発行・表示・削除 |
| `llmlb/src/web/dashboard/src/components/auth` | `AuthLayout.tsx`、`PasswordStrengthMeter.tsx` | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 認証画面の枠とパスワード強度 |
| `llmlb/src/web/dashboard/src/components/users` | `UserModal.test.tsx`、`UserModal.tsx` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md)、[SPEC-46feb631](SPEC-46feb631/spec.md)、[SPEC-b0453ec1](SPEC-b0453ec1/spec.md) | ユーザー・登録申請 |
| `llmlb/src/web/dashboard/src/components/audit` | `AuditLogFilters.tsx`、`AuditLogTable.tsx`、`HashChainStatus.tsx` | [SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | 絞り込み・一覧・ハッシュ鎖の状態 |
| `llmlb/src/web/dashboard/src/components/dashboard` | `Header.test.tsx`、`Header.tsx`、`OperationsOverview.activity.test.tsx`、`OperationsOverview.tsx`、`ActivityConnectionStatus.test.tsx`、`ActivityConnectionStatus.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。概要・活動・接続状態とナビゲーション。チャートのキー操作は未記載 |
| `llmlb/src/web/dashboard/src/components/dashboard` | `ActivityIndicator.test.tsx`、`ActivityIndicator.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。概要・活動・接続状態とナビゲーション。チャートのキー操作は未記載 |
| `llmlb/src/web/dashboard/src/components/dashboard` | `EndpointDetailModal.tsx`、`EndpointDetails.test.tsx`、`EndpointModelsTable.tsx`、`EndpointRequestChart.tsx`、`EndpointTable.test.tsx`、`EndpointTable.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 接続先一覧・詳細・並べ替え |
| `llmlb/src/web/dashboard/src/components/dashboard` | `endpointSorting.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 接続先一覧・詳細・並べ替え |
| `llmlb/src/web/dashboard/src/components/dashboard` | `ModelAddWizard.tsx`、`ModelDeleteDialog.tsx`、`ModelDownloadDialog.tsx`、`ModelIdentity.tsx`、`ModelOperations.test.ts`、`ModelsTable.test.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | Models・追加・削除・配備 |
| `llmlb/src/web/dashboard/src/components/dashboard` | `ModelsTable.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | Models・追加・削除・配備 |
| `llmlb/src/web/dashboard/src/components/dashboard` | `RequestHistoryTable.test.tsx`、`RequestHistoryTable.tsx`、`TokenStatsSection.test.tsx`、`TokenStatsSection.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | UsageとRequests |
| `llmlb/src/web/dashboard/src/components/dashboard` | `AlertThresholdSettings.tsx`、`ClientBarChart.tsx`、`ClientDrilldown.tsx`、`ClientRankingTable.tsx`、`ClientViewModels.test.ts`、`ClientsTab.test.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | Traffic・IPごとの内訳と閾値 |
| `llmlb/src/web/dashboard/src/components/dashboard` | `ClientsTab.tsx`、`ModelDistributionPie.tsx`、`RequestHeatmap.tsx`、`UniqueIpTimeline.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | Traffic・IPごとの内訳と閾値 |
| `llmlb/src/web/dashboard/src/components/dashboard` | `LogViewer.test.tsx`、`LogViewer.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | Systemのログ |
| `llmlb/src/web/dashboard/src/components/notifications` | `NotificationSettingsModal.test.tsx`、`NotificationSettingsModal.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 通知設定 |
| `llmlb/src/web/dashboard/src/components/playground` | `ChatForm.tsx`、`CurlDialog.tsx`、`MarkdownMessage.tsx`、`MessageList.tsx`、`PlaygroundBase.tsx`、`SettingsDialog.tsx` | [SPEC-f9a001de](SPEC-f9a001de/spec.md) | 一部。チャット・設定・添付・cURL・推論文の折り畳み・回答コピー |
| `llmlb/src/web/dashboard/src/components/playground` | `index.ts`、`types.test.ts`、`types.ts` | [SPEC-f9a001de](SPEC-f9a001de/spec.md) | 一部。チャット・設定・添付・cURL・推論文の折り畳み・回答コピー |
| `llmlb/src/web/dashboard/src/components/ui` | `table-pagination.tsx` | [SPEC-f8f85227](SPEC-f8f85227/spec.md) | 監査ログのページ切替 |
| `llmlb/src/web/dashboard/src/components/ui` | `alert-dialog.tsx`、`badge.tsx`、`button.tsx`、`card.tsx`、`checkbox.tsx`、`dialog.tsx` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | 関連。画面の共通部品。部品単体の挙動は未記載 |
| `llmlb/src/web/dashboard/src/components/ui` | `dropdown-menu.tsx`、`empty-state.tsx`、`input.tsx`、`label.tsx`、`progress.tsx`、`scroll-area.tsx` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | 関連。画面の共通部品。部品単体の挙動は未記載 |
| `llmlb/src/web/dashboard/src/components/ui` | `select.tsx`、`separator.tsx`、`skeleton.tsx`、`switch.tsx`、`table.tsx`、`tabs.tsx` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | 関連。画面の共通部品。部品単体の挙動は未記載 |
| `llmlb/src/web/dashboard/src/components/ui` | `textarea.tsx`、`toast.tsx`、`toaster.tsx`、`tooltip.tsx` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | 関連。画面の共通部品。部品単体の挙動は未記載 |

### Dashboard の状態管理と通信

| ディレクトリ | ファイル | 仕様 | 範囲・未仕様の理由 |
| --- | --- | --- | --- |
| `llmlb/src/web/dashboard/src/hooks` | `useAuth.tsx` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-5165f92f](SPEC-5165f92f/spec.md) | セッション確認と画面遷移 |
| `llmlb/src/web/dashboard/src/hooks` | `dashboardSubscriptions.test.ts`、`dashboardSubscriptions.ts`、`useInvalidateOn.test.tsx`、`useInvalidateOn.ts`、`useWebSocket.test.tsx`、`useWebSocket.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。活動の更新と接続状態。再接続・再取得の条件は未記載 |
| `llmlb/src/web/dashboard/src/hooks` | `useNotificationSettingsViewModel.ts`、`useTheme.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 通知設定とテーマ |
| `llmlb/src/web/dashboard/src/hooks` | `usePlayground.ts` | [SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-de1fe3e3](SPEC-de1fe3e3/spec.md) | 会話・停止・画像生成。LBの会話の端末保存禁止と消去（DATA-001） |
| `llmlb/src/web/dashboard/src/hooks` | `use-toast.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | 関連。操作結果の通知 |
| `llmlb/src/web/dashboard/src/lib` | `dashboardResources.ts`、`dashboardResources.type-test.ts`、`endpoint-errors.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | ダッシュボードの取得対象と接続先エラー |
| `llmlb/src/web/dashboard/src/lib` | `queryKeys.ts` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | 関連。ユーザー管理・監視・試行・監査の取得キー |
| `llmlb/src/web/dashboard/src/lib` | `reasoning.ts` | [SPEC-f9a001de](SPEC-f9a001de/spec.md) | 両Playgroundの推論文と最終回答の分離 |
| `llmlb/src/web/dashboard/src/lib` | `utils.ts` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | 関連。共通の表示補助 |
| `llmlb/src/web/dashboard/src/lib/api` | `api-keys.ts`、`registration-requests.ts`、`users.ts` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md)、[SPEC-46feb631](SPEC-46feb631/spec.md) | キー・申請・ユーザー管理 |
| `llmlb/src/web/dashboard/src/lib/api` | `auth.ts` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md) | 認証・パスワード |
| `llmlb/src/web/dashboard/src/lib/api` | `audit-log.ts` | [SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | 監査検索・検証 |
| `llmlb/src/web/dashboard/src/lib/api` | `catalog.ts`、`clients.ts`、`dashboard.ts`、`notifications.ts`、`system.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 監視・カタログ・通知と更新設定 |
| `llmlb/src/web/dashboard/src/lib/api` | `endpoints.ts`、`models.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md) | 接続先・モデルと試行 |
| `llmlb/src/web/dashboard/src/lib/api` | `chat.ts` | [SPEC-f9a001de](SPEC-f9a001de/spec.md) | 会話の送信 |
| `llmlb/src/web/dashboard/src/lib/api` | `client.ts`、`index.ts` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-f9a001de](SPEC-f9a001de/spec.md)、[SPEC-f8f85227](SPEC-f8f85227/spec.md) | 関連。共通のAPI呼び出しと公開窓口 |
| `llmlb/src/web/dashboard/src/viewmodels` | `useApiKeyModalViewModel.ts`、`useManagementModalsViewModel.test.tsx`、`useRegistrationRequestsViewModel.ts`、`useUserModalViewModel.ts` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md) | キー・ユーザーと申請 |
| `llmlb/src/web/dashboard/src/viewmodels` | `dashboardResourceCoverage.test.tsx`、`useDashboardDataViewModel.activity.test.tsx`、`useDashboardDataViewModel.ts`、`useDashboardViewModel.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-5165f92f](SPEC-5165f92f/spec.md) | 概要・活動・各タブ |
| `llmlb/src/web/dashboard/src/viewmodels` | `useEndpointDetailViewModel.ts`、`useEndpointDetailsViewModel.test.tsx`、`useEndpointModelTpsViewModel.test.tsx`、`useEndpointModelTpsViewModel.ts`、`useEndpointModelsTableViewModel.ts`、`useEndpointRequestChartViewModel.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。接続先の一覧と詳細。TPSの集約規則は未記載 |
| `llmlb/src/web/dashboard/src/viewmodels` | `useEndpointTableViewModel.test.tsx`、`useEndpointTableViewModel.ts`、`useEndpointViewModel.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。接続先の一覧と詳細。TPSの集約規則は未記載 |
| `llmlb/src/web/dashboard/src/viewmodels` | `useModelAddWizardViewModel.ts`、`useModelDeleteDialogViewModel.ts`、`useModelDownloadDialogViewModel.structure.test.ts`、`useModelDownloadDialogViewModel.test.tsx`、`useModelDownloadDialogViewModel.ts`、`useModelEndpointStatsViewModel.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。Modelsと配備。API別の集計条件は未記載 |
| `llmlb/src/web/dashboard/src/viewmodels` | `useModelOperationsViewModel.test.tsx`、`useModelsTableViewModel.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 一部。Modelsと配備。API別の集計条件は未記載 |
| `llmlb/src/web/dashboard/src/viewmodels` | `useTokenStatsViewModel.structure.test.ts`、`useTokenStatsViewModel.test.tsx`、`useTokenStatsViewModel.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | Usageのトークン統計 |
| `llmlb/src/web/dashboard/src/viewmodels` | `useAlertThresholdSettingsViewModel.test.tsx`、`useAlertThresholdSettingsViewModel.ts`、`useClientDrilldownViewModel.ts`、`useClientsTabViewModel.ts`、`useClientsViewModels.test.tsx` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | Trafficと閾値 |
| `llmlb/src/web/dashboard/src/viewmodels` | `logsThresholdViews.test.ts`、`useLogViewerViewModel.test.tsx`、`useLogViewerViewModel.ts`、`useSystemUpdateViewModel.ts` | [SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | ログと本体更新・関連テスト |
| `llmlb/src/web/dashboard/src/viewmodels` | `useEndpointPlaygroundViewModel.ts`、`useLoadBalancerPlaygroundViewModel.ts` | [SPEC-f9a001de](SPEC-f9a001de/spec.md) | 指定先・LB経由の試行 |
| `llmlb/src/web/dashboard/src/viewmodels` | `useAuditLogViewModel.test.tsx`、`useAuditLogViewModel.ts` | [SPEC-f8f85227](SPEC-f8f85227/spec.md) | 監査画面の状態と取得 |
| `llmlb/src/web/dashboard/src/test` | `fake-websocket.ts`、`render.tsx`、`setup.ts` | 未仕様 | テスト環境・描画補助・通信の代替 |

### SQLite のスキーマ

| ディレクトリ | ファイル | 仕様 | 範囲・未仕様の理由 |
| --- | --- | --- | --- |
| `llmlb/migrations` | `001_init.sql` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md)、[SPEC-46feb631](SPEC-46feb631/spec.md) | 一部。アカウントと履歴の初期定義 |
| `llmlb/migrations` | `002_invitations.sql`、`027_add_invitation_keys.sql` | [SPEC-30cb8020](SPEC-30cb8020/spec.md) | 関連。過去の招待用テーブル。現行登録での招待を意味しない |
| `llmlb/migrations` | `003_api_key_scopes.sql`、`009_add_api_key_prefix.sql`、`012_add_api_key_permissions.sql`、`017_invalidate_legacy_api_keys.sql`、`021_add_must_change_password.sql`、`023_add_api_key_name_uniqueness.sql` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md) | 関連。キー・パスワード・メール・登録申請 |
| `llmlb/migrations` | `024_allow_legacy_duplicate_api_key_updates.sql`、`029_add_password_changed_at.sql`、`032_add_password_reset_tokens.sql`、`20261001043458_add_users_email.sql`、`20261014154501_registration_requests.sql` | [SPEC-30cb8020](SPEC-30cb8020/spec.md)、[SPEC-33142d58](SPEC-33142d58/spec.md) | 関連。キー・パスワード・メール・登録申請。登録申請の表は K-07 で廃止予定（既存のマイグレーションは消さない） |
| `llmlb/migrations` | `004_add_token_statistics.sql`、`018_add_client_ip_tracking.sql`、`020_rename_node_to_endpoint_in_request_history.sql` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。要求履歴・トークン・IP |
| `llmlb/migrations` | `005_add_endpoints.sql`、`008_add_device_info.sql`、`010_add_endpoint_type.sql`、`011_add_endpoint_type_metadata.sql`、`014_add_endpoint_request_stats.sql`、`015_remove_endpoint_type_metadata.sql` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。接続先と負荷・統計 |
| `llmlb/migrations` | `016_add_tps_columns.sql`、`022_add_api_kind_to_daily_stats.sql` | [SPEC-93f145d3](SPEC-93f145d3/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。接続先と負荷・統計 |
| `llmlb/migrations` | `006_add_responses_api_support.sql`、`007_add_endpoint_capabilities.sql`、`013_remove_responses_api_support.sql` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-93f145d3](SPEC-93f145d3/spec.md) | 関連。対応API・能力の定義と変更履歴 |
| `llmlb/migrations` | `019_audit_log.sql`、`026_rebuild_audit_log_fts.sql`、`030_add_audit_hash_chain_version.sql` | [SPEC-f8f85227](SPEC-f8f85227/spec.md)、[SPEC-a826b293](SPEC-a826b293/spec.md) | 監査行・全文検索・ハッシュ鎖 |
| `llmlb/migrations` | `025_add_canonical_name.sql` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md)、[SPEC-6d1e2454](SPEC-6d1e2454/spec.md) | 関連。モデルの正規名 |
| `llmlb/migrations` | `028_reset_dashboard_operational_metrics.sql` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | 移行時の履歴・日次統計・接続先件数のリセット |
| `llmlb/migrations` | `031_add_cloud_request_metrics.sql` | [SPEC-0287c2d1](SPEC-0287c2d1/spec.md) | 関連。クラウド計測の日別集計に使う保存行 |

<!-- spec-map:end -->
