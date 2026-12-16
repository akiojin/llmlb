<!-- artifact:spec BEGIN -->

# SPEC-f8f85227　監査ログの記録・検索・検証

| 仕様ID | 状態 | 版 | コード基準 | 作成日 |
| --- | --- | --- | --- | --- |
| SPEC-f8f85227 | 下書き（as-is） | 3 | `b2b0dff7` | 2026-12-13 |

## 背景と範囲

管理者がHTTP操作の履歴を検索し、保存済みバッチの整合性を確認する範囲を記録する。Audit Log、推論の要求・応答履歴、Systemの運用ログは別の記録である。監査の成功判定は推論ストリームの完走判定を兼ねない。

## 対象コード

- `llmlb/src/` の [audit/middleware.rs](../../llmlb/src/audit/middleware.rs)、`audit/writer.rs`、`audit/hash_chain.rs`、`db/migrations.rs`、`db/audit_log.rs` と `db/audit_log/`、`api/audit_log.rs` の記録・保存・検索・検証、および `llmlb/migrations/` の監査関連SQLを扱う。
- `llmlb/src/web/dashboard/src/` の [pages/AuditLog.tsx](../../llmlb/src/web/dashboard/src/pages/AuditLog.tsx)、`viewmodels/useAuditLogViewModel.ts`、`components/audit/`、`lib/api/audit-log.ts` が画面側の対象。SystemのLBログとは保存先と用途が異なる。

ファイル別の対応と他の仕様との重なりは[コード → SPEC 対応表](../README.md#spec-map)を参照。

## ユビキタス言語・主要エンティティ

- 監査行は対象HTTP要求への応答生成時に作られる記録。バッチは後からまとめてハッシュ鎖に組み込まれた単位。未割当行と移行行は区別する。
- 主DBは現用の検索・検証対象。アーカイブは古いデータの移管先。検索対象に加える操作と鎖の検証は独立している。

## ユーザーシナリオと受け入れシナリオ

- US-001　運用者として、どの操作が誰の記録となるかを理解する。（AC-001、AC-002、AC-003）
- US-002　管理者として、ロールを確認して画面・APIから対象を検索する。（AC-004、AC-005、AC-006、AC-007）
- US-003　管理者として、保管対象と整合性検証の範囲を判断する。（AC-008、AC-009、AC-010、AC-011、AC-012）

## 機能要件

| ID | 現行の振る舞い | コード上の根拠 |
| --- | --- | --- |
| FR-001 | HTTPルーター全体が対象。/ws とその配下、/health、/api/dashboard/events、/dashboard/ 配下で静的拡張子（js、css、png、jpg、svg、ico、woff、woff2、map）に終わるパスは除外する。HTMLや推論のストリームを一律には除外しない。 | [router.rs L20](../../llmlb/src/api/router.rs#L20-L47)、[middleware.rs L22](../../llmlb/src/audit/middleware.rs#L22-L59) |
| FR-002 | 記録はUTCの応答生成時刻、メソッド、クエリを除くパス、HTTP状態、所要ミリ秒、送信元IP等。IPは転送ヘッダー先頭、実IPヘッダー、接続元の順で取得。要求・応答本文はこの監査行にそのまま保存しない。 | [middleware.rs L53](../../llmlb/src/audit/middleware.rs#L53-L132) |
| FR-003 | 応答に付いた認証情報で主体を決める。APIキー情報があればキーIDと発行者、JWTのみならその主体ID、両方なければ匿名。ユーザー名の補完はしない。認証失敗の詳細やトークン量は任意で、常時記録される前提を置けない。 | [middleware.rs L84](../../llmlb/src/audit/middleware.rs#L84-L131)、[middleware.rs L138](../../llmlb/src/audit/middleware.rs#L138-L173) |
| FR-004 | #audit-log はAdminだけが一覧を取得。権限外ではAccess Deniedと戻る操作を表示。APIも変更必須を解消したAdminのJWTが必要。APIキー向けの推論権限では利用できない。 | [AuditLog.tsx L16](../../llmlb/src/web/dashboard/src/pages/AuditLog.tsx#L16-L73)、[useAuditLogViewModel.ts L47](../../llmlb/src/web/dashboard/src/viewmodels/useAuditLogViewModel.ts#L47-L62)、[dashboard.rs L169](../../llmlb/src/api/router/dashboard.rs#L169-L178)、[dashboard.rs L200](../../llmlb/src/api/router/dashboard.rs#L200-L210) |
| FR-005 | 画面は50件単位。検索語の反映は入力停止から300ミリ秒後。主体・メソッド・状態・検索語を変えると先頭ページ。相対時刻、パス、主体、IP、処理時間、トークンを表示し、IPからTrafficへ進む。時間やトークンの欠測表示は横線。 一覧取得の失敗専用の表示はなく、検証操作には個別のエラー表示がある。 | [useAuditLogViewModel.ts L47](../../llmlb/src/web/dashboard/src/viewmodels/useAuditLogViewModel.ts#L47-L123)、[AuditLog.tsx L16](../../llmlb/src/web/dashboard/src/pages/AuditLog.tsx#L16-L73) |
| FR-006 | GET /api/dashboard/audit-logs はJSON。主体種別・ID、メソッド、パス、HTTP状態は一致、日時は両端を含む範囲、IPは前方一致で絞り込む。全文検索の対象にパス・主体・IP・詳細があり、新しい順で返す。 | [audit_log.rs L18](../../llmlb/src/api/audit_log.rs#L18-L84)、[audit_log.rs L133](../../llmlb/src/api/audit_log.rs#L133-L183)、[audit_log.rs L373](../../llmlb/src/db/audit_log.rs#L373-L423)、[audit_log.rs L448](../../llmlb/src/db/audit_log.rs#L448-L460)、[026_rebuild_audit_log_fts.sql L11](../../llmlb/migrations/026_rebuild_audit_log_fts.sql#L11-L23) |
| FR-007 | 通常は主DBだけを検索。include_archive=trueかつ利用可能な別DBがある場合に主DBと統合し、時刻順でページを切り出す。別DBが利用できない場合は主DBのみ。 | [audit_log.rs L151](../../llmlb/src/api/audit_log.rs#L151-L232) |
| FR-008 | 同じAPI配下のGET stats は主DBの総数、直近24時間、メソッド別、主体別を返す。POST verify は主DBのバッチ鎖を検証。画面は進行中、検証済みバッチ数、整合しないバッチ、検証処理のエラーを区別する。 | [audit_log.rs L235](../../llmlb/src/api/audit_log.rs#L235-L272)、[HashChainStatus.tsx L11](../../llmlb/src/web/dashboard/src/components/audit/HashChainStatus.tsx#L11-L39)、[useAuditLogViewModel.ts L80](../../llmlb/src/web/dashboard/src/viewmodels/useAuditLogViewModel.ts#L80-L96) |
| FR-009 | 通常の記録は非同期で、残件のある書込周期にまとめて保存。前回からバッチ周期を経過した場合に鎖を作る。送信側が閉じて未処理分が残る場合も保存とバッチ生成を試みる。移行行は通常の未割当分に含めない。 | [writer.rs L62](../../llmlb/src/audit/writer.rs#L62-L152)、[audit_log.rs L330](../../llmlb/src/db/audit_log.rs#L330-L337)、[019_audit_log.sql L73](../../llmlb/migrations/019_audit_log.sql#L73-L95) |
| FR-010 | ハッシュの対象は時刻、メソッド、パス、状態、主体種別・IDとIP。詳細欄や管理変更の前後値を個別に検証しない。バッチは前のハッシュに連結する。全項目や未記録の操作を検証する機能ではない。バッチ0件でも整合判定は有効になり得る。 | [hash_chain.rs L33](../../llmlb/src/audit/hash_chain.rs#L33-L51)、[hash_chain.rs L75](../../llmlb/src/audit/hash_chain.rs#L75-L102)、[hash_chain.rs L145](../../llmlb/src/audit/hash_chain.rs#L145-L219) |
| FR-011 | アーカイブ初期化成功時は、保持期間より古い完結バッチと該当する未割当行を別DBへ移す。バッチの時期は終了時刻で判定。主DBに残る鎖を再計算する。 | [bootstrap.rs L269](../../llmlb/src/bootstrap.rs#L269-L319)、[archive.rs L166](../../llmlb/src/db/audit_log/archive.rs#L166-L220)、[archive.rs L230](../../llmlb/src/db/audit_log/archive.rs#L230-L353) |
| FR-012 | 起動時、SQL移行後に主DBの監査鎖方式を確認する。方式2なら再計算しない。方式1なら既存の連結、件数、旧式または現行式のハッシュ等を検査し、現行方式への再計算と方式更新を同じトランザクションで行う。検査不一致や未対応の方式では移行を失敗させる。 | [起動](../../llmlb/src/bootstrap.rs#L72-L79)、[移行順序](../../llmlb/src/db/migrations.rs#L209-L230)、[方式の判定](../../llmlb/src/db/audit_log/batch_hash.rs#L12-L53)、[検査と確定](../../llmlb/src/db/audit_log/batch_hash.rs#L162-L248) |

## 受け入れ基準

現行の再現条件を示す。チェック欄は実行結果の記入用で、制約・欠陥を将来も維持する合意を意味しない。

- [ ] AC-001 （US-001、FR-001、FR-002）**Given** 対象要求、ヘルスチェック、Dashboardイベント取得があり **When** 監査行が保存されるまで待つ。 **Then** 対象要求だけが記録され、クエリ文字列はパスに含まれない。
- [ ] AC-002 （US-001、FR-002、FR-003）**Given** JWT、キー、認証情報なしの各応答で **When** 主体を比較する。 **Then** ユーザーID、キーIDと発行者、匿名が対応し、発行者が利用組織を表すことはない。
- [ ] AC-003 （US-001、FR-001、FR-002）**Given** 推論の応答がストリームで始まり **When** その後途中で切断する。 **Then** 応答生成時のHTTP状態から最後まで配信できたとは判定できない。
- [ ] AC-004 （US-002、FR-004）**Given** Viewerが **When** 監査のハッシュを指定して開く。 **Then** 一覧を取得せずAccess Deniedを表示し、Dashboardに戻れる。
- [ ] AC-005 （US-002、FR-005）**Given** Adminが2ページ目で **When** 検索語を入力し確定を待つ。 **Then** 先頭ページに戻る。IPのある行から対象IPのTrafficに遷移できる。
- [ ] AC-006 （US-002、FR-006、NFR-001）**Given** Adminが検索APIで **When** ページ指定を省略し、次にCSVを指定する。 **Then** 前者は先頭50件までのJSON、後者は400となる。
- [ ] AC-007 （US-002、FR-007、NFR-001）**Given** 主DBとアーカイブの該当行の合計が1万件を超え **When** アーカイブ込みで検索する。 **Then** 到達可能な先頭1万件が上限となり、総数も制限される。
- [ ] AC-008 （US-003、FR-008、FR-010）**Given** バッチが1件もない主DBで **When** 検証する。 **Then** 検証済み0件で有効と返り得る。未割当行まで検証済みとは表示件数から判断できない。
- [ ] AC-009 （US-003、FR-009、NFR-002）**Given** 記録がバッファに残り **When** 送信側を全て閉じる。 **Then** 残件の書込とバッチ化を試みる。強制終了時の記録保証にはならない。
- [ ] AC-010 （US-003、FR-007、FR-008、FR-011、NFR-003）**Given** アーカイブが有効で移管対象があり **When** 移管処理後に通常検索とアーカイブ込みの検索を比較する。 **Then** 古い対象は通常検索から外れ、統合検索の範囲内で参照できる。主DB検証は別DBまで検証しない。
- [ ] AC-011 （US-003、FR-008、FR-010）**Given** 検証対象のバッチの整合が取れない状態で **When** 画面から検証を実行する。 **Then** 不整合なバッチを示す。検証処理自体が失敗した場合の表示とは区別する。
- [ ] AC-012 （US-003、FR-010、FR-012）**Given** 主DBで方式1のバッチがあり、保存済みハッシュが両方式の計算結果と異なるとき **When** 起動時の移行を行う。 **Then** 移行は失敗し、不一致の行を正しい履歴として方式2に書き直さない。

## 非機能要件

| ID | 観測できる制約・確認範囲 | 根拠 |
| --- | --- | --- |
| NFR-001 | 一覧の既定は1ページ目、50件。ページは1〜1,000,000、件数は1〜200に補正。統合検索時は両DBから各最大10,000件を読み、統合結果も先頭10,000件に制限する。 | [audit_log.rs L47](../../llmlb/src/api/audit_log.rs#L47-L84)、[audit_log.rs L185](../../llmlb/src/api/audit_log.rs#L185-L232) |
| NFR-002 | 既定はバッファ10,000件、書込30秒、バッチ300秒。送信失敗、満杯時の古い行の破棄、DB保存失敗で欠測し得る。即時反映や全件保存の保証はない。 | [writer.rs L23](../../llmlb/src/audit/writer.rs#L23-L38)、[writer.rs L63](../../llmlb/src/audit/writer.rs#L63-L152) |
| NFR-003 | 起動時と24時間周期で鎖を確認する。アーカイブ処理も24時間周期、既定90日超で移管。別DBでの最終削除期限はこの移管から決まらない。 | [bootstrap.rs L213](../../llmlb/src/bootstrap.rs#L213-L265)、[bootstrap.rs L269](../../llmlb/src/bootstrap.rs#L269-L319) |

## 成功基準

- SC-001　主DBの検索件数、統合検索の件数、検証済みバッチ数を別の指標として照合できる。
- SC-002　除外対象、匿名、欠測、検証上の不整合と検証処理自体の失敗を区別できる。

## エッジケースと既存仕様との差異

- 方式の移行は変更操作の監査を補完しない。HTTPアクセス記録には変更前後を必須とする管理監査の保証がなく、末尾欠落の証明や独立保管の要件は別に判断する。

- [既存の監査仕様 #583](https://github.com/akiojin/llmlb/issues/583#issuecomment-6575144903) の FR-031 にあるSSE除外は現行では特定のイベントパス。FR-040の終了時処理は残件がある場合に限られる。FR-041のトークン統計については、集計機能があっても全推論への監査値付与を確認できない。
- [#1005](https://github.com/akiojin/llmlb/issues/1005#issuecomment-7354990181)・[#1011](https://github.com/akiojin/llmlb/issues/1011) のキュー変更前後の監査はない。現在のHTTP要約で、すべての設定変更の前後値や記録漏れゼロを証明できない。[#947](https://github.com/akiojin/llmlb/issues/947#issuecomment-6534004215) の組織別閲覧範囲もない。
- 旧資料の SPEC-8301d106 は監査機能の参照元。本ドラフトは現在の画面とAPIを合わせた観測範囲を別IDで管理する。

## 未決定

> **[統合後の判断](../README.md#observed-questions)**（下記の設問は第3版当時の原文）　Q-13の対象となる管理変更は秘密を除いた前後値の監査と同時に確定し、監査不能なら変更しない。Q-14のうち、削除済みアカウントのIDは監査ログに無期限に残す（[2026-12-16 本人決定](../README.md#owner-20261216)、TEN-001/FR-019）。現行の既定90日は別DBへの移管基準。削除後90日でIDを匿名化する案は不採用。[AUD-001](../../docs/business-architecture/spec-outline.md#aud-001)の移管・復元後の保持は決定済み・本文化待ち。他の項目の保存期間と検証対象・権限は別途確認する。

- Q-13　[NEEDS CLARIFICATION: どの操作について変更前後を必須にし、記録不能時に処理を成立させるか。]
- Q-14　[NEEDS CLARIFICATION: 監査とアーカイブの最終保持期限、完全性を証明する対象、検証権限をどう定めるか。]

## 関連資料

[仕様索引](../README.md) ／ [SPEC-0287c2d1 推論プロキシの受付・転送・再試行](../SPEC-0287c2d1/spec.md) ／ [SPEC-30cb8020 認証・アカウント・APIキーと組織の扱い](../SPEC-30cb8020/spec.md) ／ [SPEC-6d1e2454 Dashboard の監視・管理画面](../SPEC-6d1e2454/spec.md)。両席の評価との対応は B-01、B-06、B-17、B-18／G-05、G-11、C-06。

<!-- artifact:spec END -->
