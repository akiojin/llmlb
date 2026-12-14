<!-- artifact:spec BEGIN -->

# SPEC-e85ab89a　運用画面（領域ID UI-002）

| 仕様ID | 領域ID | 状態 | 版 | 段階 | コード基準 | 作成日 |
| --- | --- | --- | --- | --- | --- | --- |
| SPEC-e85ab89a | SPEC-UI-002 | 下書き（to-be） | 3 | M1〜M3 | `aa36c994`（`llmlb/` ツリー `50c6c295`） | 2026-12-14 |

## 背景と範囲

運用の画面を定める。対象は Overview（全体管理者と組織管理者）、Endpoints、Models、対象から開く2つの Playground。画面の骨格と出し分けは [UI-001](../SPEC-5165f92f/spec.md) に従う。

画面に出す値の定義の正本は、値を作る SPEC に置く（待機は [ALC-002](../SPEC-2fb5b95e/spec.md)、組織枠は [ALC-001](../SPEC-0c7ba206/spec.md)、利用量は MET-001）。本書は、何をどこに出すかを定める。

**材料（決定済みのものだけを使う）**

- 統合モックの現行形（版 `aa36c994`）: 全体管理者の Overview・Endpoints・Models、組織管理者の Overview・Models、Endpoint Playground、LB Playground。
- [#1005](https://github.com/akiojin/llmlb/issues/1005) のうちダッシュボード表示に関わる決定。
  - Q11: 組織別に待機数・平均待機時間・フォールバック件数を出す。待機順位は返さない。
  - Q16: 組織枠待ちは待機上限の対象外。
  - 不変条件: 対応するエンドポイントがないモデルはエラー。
- K-01（複数所属）と TEN-002 の閲覧範囲（FR-022、FR-034、AC-031、AC-033）。
- 版3: Codex 席の UI 相互レビュー（[ui-spec-review.md](../../docs/business-architecture/ui-spec-review.md)、取り込み元 `3ff034e5`）。推奨で確定の UL-12 と、決定済み事項（T-1、O-21、U-02、ALC-001 版2、ALC-002 版2）から直せる指摘 UR-04・UR-05・UR-07・UR-10〜UR-12・UR-14。変更点は「版3の変更」を参照

モックの扱いは UI-001 と同じ。他の文書で未決定とされた事項をモックが仮の形で表している場合は、本文では未決定に残した。

### 識別子

- 仕様IDは `SPEC-e85ab89a` で固定する。`SPEC-UI-002` は骨子の領域IDの別名。
- 骨子 §4.24 の AC-01〜AC-05 のうち、意味を保てたものは番号の値を保って3桁化した（T-4）。

## 対象コード

- 現行の画面: [Dashboard.tsx](../../llmlb/src/web/dashboard/src/pages/Dashboard.tsx#L480-L571)（Endpoints・Models・Statistics・History・Clients・Logs のタブ）
- 概況の取得: [overview.rs](../../llmlb/src/api/dashboard/overview.rs)
- Playground: [EndpointPlayground.tsx](../../llmlb/src/web/dashboard/src/pages/EndpointPlayground.tsx)、[LoadBalancerPlayground.tsx](../../llmlb/src/web/dashboard/src/pages/LoadBalancerPlayground.tsx)

## ユビキタス言語

- **組織枠待ち（Slot waiters）**: 組織の同時実行枠が空くのを待つ要求。待機上限の対象外（ALC-001）。
- **ノード待ち（Queued）**: エンドポイントの空きを待つ要求（ALC-002）。
- **フォールバック**: 待機上限か待機数上限に達し、待たずに最も空いた先へ送ったこと（ALC-002）。
- **要対応（Needs attention）**: 運用者の操作が要る事象の一覧。

## ユーザーシナリオ

- US-001　全体管理者として、全体が正常に処理できているかと、どの組織が待っているかを1画面で把握する。（AC-006、AC-007、AC-017）
- US-002　組織管理者として、自組織の実行・待機・利用の状況だけを見る。（AC-003、AC-008、AC-020、AC-022）
- US-003　全体管理者として、エンドポイントとモデルの状態を確かめ、問題の先へすぐ移る。（AC-009、AC-010、AC-011、AC-021、AC-027、AC-028）
- US-004　Playground の利用者として、どの先で、どれだけ待って処理されたかを確かめる。（AC-012、AC-013、AC-014、AC-024、AC-025、AC-026）

## 機能要件

| ID | 要件 | 出典 |
| --- | --- | --- |
| FR-001 | 全体管理者の Overview は、上から判定行、主要指標6個（Active requests、Queued requests、Request rate、Output speed、Success · 24 h、Endpoints online）、推移、Routing order、Needs attention、Queue by organization の順に置く。 | モック |
| FR-002 | Queue by organization は組織ごとに、実行中と同時実行枠、組織枠待ち、ノード待ちと実効の待機数上限、Avg wait · 15 min、実効の待機上限（0 は `Off`）、Fallbacks · 15 min を出す。組織枠待ちはノード待ち・平均・フォールバックと別の列にする。待機順位は出さない。フッターに全組織の合計を出す。 | Q11、Q16、モック |
| FR-003 | 組織管理者の Overview は、判定行の位置に自組織名を置き、自組織の値だけを出す。全体の合計や他組織の数など、他組織の存在を推測させる値は出さない。 | TEN-002/FR-034、モック |
| FR-004 | Needs attention は重大度（critical、warning、info）順に並べ、各項目に遷移先を付ける。critical はエンドポイントのオフラインと未帰属キーの推論拒否。warning は成功率95%未満、組織の待機が上限の75%以上、提供先のないモデル。info は組織の同時実行枠到達と組織枠待ち、登録申請、更新あり。 | モック、TEN-002/FR-027 |
| FR-005 | 組織管理者の Needs attention は、自組織に関わる項目（枠到達、待機の逼迫、利用できるモデルの提供停止）だけにする。 | TEN-002/FR-034、モック |
| FR-006 | Routing order は、オンラインで TPS 計測済みのエンドポイントを TPS の高い順に並べる。画像・音声専用、オフライン、Pending は「Not ranked by TPS」に分け、理由を出す。 | モック、CLAUDE.md の TPS 方針 |
| FR-007 | Endpoints は検索、状態の絞り込み（All、Online、Needs attention、Offline、Pending）、Runtime の絞り込み、追加を持つ。行から詳細のドロワーを開き、モデル名から Models へ移る。成功率が95%未満のオンラインの先は `Online · errors` と出す。 | モック |
| FR-008 | Models は検索、Availability（Ready、Caching、Unavailable）、API の絞り込みを持つ。行を展開すると提供エンドポイントを出す。提供先がすべてオフラインのモデルは `Unavailable` とし、理由を行に出す。 | モック |
| FR-009 | 組織管理者の Models は、選択中の組織が使えるプールのモデルだけを出し、エンドポイントの詳細へは移れない。 | TEN-002/AC-031、モック |
| FR-010 | Endpoint Playground は送信先を固定し、そのことを画面上部に常に出す（`Fixed endpoint · no load balancing`）。送信先を変える操作は置かない。Online でない先や存在しない ID では送信欄を出さない。 | モック |
| FR-011 | LB Playground は、応答ごとに待機時間、所要時間、出力トークン数、tok/s と、応答ヘッダー `x-queue-status`・`x-queue-wait-ms` を出す。 | モック、#1005 不変条件（ヘッダーは現行維持） |
| FR-012 | LB Playground で組織を切り替えると、会話・設定・候補・履歴を消す。切替前に送った要求の応答は新しい画面に描かない。 | TEN-002/AC-033、モック |
| FR-013 | 対応するエンドポイントがないモデルへの要求は、混雑と区別したエラー（`no_capable_nodes`）として応答欄に出す。 | #1005 不変条件、モック |
| FR-014 | Playground の送信は Enter、改行は Shift + Enter とし、IME の変換確定中の Enter では送信しない。最大出力トークンは 1〜32,768 で検証する。 | モック（現行製品と同じ） |
| FR-015 | 組織別の待機の値の閲覧範囲は ALC-002/FR-016 に従う。全体管理者は全組織、組織管理者は自組織だけ（Overview の KPI を含む）。待機順位・他組織の値・基盤情報は出さない。 | AL-05（2026-12-14 確定）、モック |
| FR-016 | 欠番。後継は FR-021（待機無効の即時選択を件数で別に出すよう改めた） | ― |
| FR-017 | Playground の送信は、送信者が所属する組織のコンテキストでだけ行える。全体管理者の権限は、画面を開く権限であって送信先の組織を選ぶ権限ではない。送信者に利用できる所属と許可プールがなければ、送信欄を出さずに理由を出す。検証用の組織と枠の扱いは Q-U2-05。 | K-01、TEN-002/FR-022・FR-024 |
| FR-018 | 外部顧客の組織（Internal 以外）の Playground の会話は、ブラウザに永続保存せず、再読み込み・「戻る」で復元しない。サインアウトと組織の切替で、会話・添付・システムプロンプトを消す。処理中に切り替えても旧い応答を描かず、受付時の組織に計上する。社内の組織の扱いは Q-U2-08。 | O-21、TEN-002/AC-025・AC-033 |
| FR-019 | LB Playground の待機ヘッダーは、受け取った値をそのまま出す。`x-queue-wait-ms` が0でも、ヘッダーがあれば `queued` と出す。ヘッダーの有無を待機時間の値から推定しない。組織枠待ちだけの要求や、待機上限0でも組織枠を待った要求を、ノード待ちと同じ表示にしない。 | Q11、Q4、Q16、ALC-001/FR-002 |
| FR-020 | Running / concurrency limit は、ALC-001 の使用中（予約＋実行中）を同時実行枠と比べて出し、そのうちの予約を区別して示す。実行中が枠未満でも予約で枠が埋まっていれば、組織枠待ちがある理由が画面で分かるようにする。 | ALC-001/FR-011（版2） |
| FR-021 | Fallbacks · 15 min は ALC-002/FR-017 の総数（時間切れ＋満杯）を出し、内訳（timeout、full）を添える。待機上限0・キュー数上限0による即時選択は総数に含めず、直近15分の件数として別に出す。途中で設定を戻しても、15分の窓にある件数は残す。 | AL-07（確定）、ALC-002/FR-017・AC-017 |
| FR-022 | Routing order は、TPS の比較であることを見出しで示し、次の要求の送信先の順と誤認させない。実際の送信先と選択の理由は、要求ごとに（LB Playground の全体管理者向けの表示で）示す。 | ALC-007/FR-001・FR-002・FR-006（容量・負荷・即時選択を考慮） |
| FR-023 | 組織管理者には、UI-001/FR-019 に従い、Models の行の展開（提供エンドポイント）、Playground の候補・送信先名を出さない。問い合わせには要求 ID を出す。 | T-1、UI-001/FR-019 |
| FR-024 | エンドポイント詳細の24時間のヘルス帯は、死活の確認の履歴を観測時刻で24時間に区切って作る。要求が0件でも死活の確認があれば観測ありとする。観測がない区間は欠測として描き、推論の成功率で補わない。 | UL-12（推奨で確定）、U-02 |
| FR-025 | 待機の逼迫の警告（上限の75%以上）は、キュー数上限が0の組織では出さない。0件を分母にしない。 | ALC-002/FR-018、Q7 |

範囲外: Requests・Usage・System・Notifications の画面（UI-001 Q-U1-03）、値の計算方法（ALC-002、MET-001）。

## 受け入れ基準

- [ ] AC-002 （US-001、FR-002）**Given** 直近15分に待機を終えた要求がない組織で **When** Avg wait · 15 min を見る。 **Then** `—` と出て、`0` とは区別される。
- [ ] AC-003 （US-002、FR-003、FR-005）**Given** 組織管理者で **When** Overview を見る。 **Then** 自組織の名前と値だけが出て、全体の合計・他組織の数・他組織に関わる要対応は出ない。
- [ ] AC-006 （US-001、FR-004）**Given** オフラインのエンドポイントと、待機が上限の75%以上の組織があるとき **When** Needs attention を見る。 **Then** 前者が critical、後者が warning として critical から順に並び、それぞれの遷移先へ移れる。
- [ ] AC-007 （US-001、FR-002）**Given** 組織 A に待機上限の上書き0があるとき **When** Queue by organization を見る。 **Then** A の Wait limit が `Off` と出る。
- [ ] AC-008 （US-002、FR-009）**Given** 組織管理者の組織が使えないプールにだけあるモデルがあるとき **When** Models を見る。 **Then** そのモデルは出ず、件数・検索・展開にも現れない。
- [ ] AC-009 （US-003、FR-007）**Given** 成功率90%のオンラインのエンドポイントがあるとき **When** Endpoints を見る。 **Then** `Online · errors` と出て、Needs attention の絞り込みに含まれる。
- [ ] AC-010 （US-003、FR-008）**Given** 提供先がすべてオフラインのモデルがあるとき **When** Models を見る。 **Then** `Unavailable` と理由が行に出る。
- [ ] AC-011 （US-003、FR-006）**Given** TPS 未計測のオンラインの先とオフラインの先があるとき **When** Routing order を見る。 **Then** どちらも「Not ranked by TPS」の下に理由付きで出て、順位を持たない。
- [ ] AC-012 （US-004、FR-011）**Given** LB Playground で待機した要求と待機しなかった要求を送ったとき **When** 応答の表示を見る。 **Then** 待機した要求にだけ `x-queue-status` が `queued` と出て、待機時間が出る。
- [ ] AC-013 （US-004、FR-012）**Given** LB Playground で会話中に **When** 組織を切り替える。 **Then** 会話・設定・候補・履歴が消え、切替前の要求の応答は新しい画面に描かれない。
- [ ] AC-014 （US-004、FR-013）**Given** 対応するエンドポイントがないモデルで **When** LB Playground から送る。 **Then** 混雑とは別のエラー `no_capable_nodes` が応答欄に出る。
- [ ] AC-015 （US-004、FR-014）**Given** Playground で日本語を変換中に **When** Enter を押す。 **Then** 送信されない。最大出力トークンに 0 や 32,769 を入れると送信されず、理由が出る。
- [ ] AC-016 （US-003、FR-010）**Given** オフラインのエンドポイントの `#playground/<id>` を全体管理者が開いたとき **When** 画面を見る。 **Then** 送信欄が出ず、状態と Endpoints への導線が出る。
- [ ] AC-017 （US-001、FR-002）**Given** 組織 A に組織枠待ちが2件、ノード待ちが3件あるとき **When** Queue by organization を見る。 **Then** A の行で Slot waiters が2、Queued now が3と別の列に出て、待機順位はどこにも出ない。
- [ ] AC-018 （US-002、FR-015）**Given** 組織管理者で **When** Overview を見る。 **Then** 自組織の Running、Slot waiters、Queued now、Avg wait · 15 min、Fallbacks · 15 min が出て、他組織の値は出ない。
- [ ] AC-019 （US-001、FR-021）**Given** ある組織で時間切れ2件、満杯1件、待機上限0による即時選択1件があったとき **When** Queue by organization を見る。 **Then** Fallbacks · 15 min は3で、内訳 timeout 2・full 1 が添えられ、待機無効の1件は総数に入らない。
- [ ] AC-020 （US-002、FR-023）**Given** 組織管理者で **When** Models の行と LB Playground の応答・履歴を見る。 **Then** 提供エンドポイントの展開、ノードの名前・URL、候補の一覧、共有プールの規模・台数は出ず、要求 ID が出る。
- [ ] AC-021 （US-003、FR-025）**Given** キュー数上限の上書きが0の組織があるとき **When** Overview の要対応と Queue by organization を見る。 **Then** その組織に待機の逼迫の警告は出ず、Queued now の上限は `Off` と出る。
- [ ] AC-022 （US-002、FR-020）**Given** K = 1 の組織で、実行中0件・予約1件・組織枠待ち1件のとき **When** Overview を見る。 **Then** 同時実行枠は1 / 1（予約1）と出て、組織枠待ちが1件ある理由が分かる。
- [ ] AC-023 （US-001、FR-021）**Given** 直近15分に、待機上限0の間の即時選択が2件あり、その後に待機上限を120秒へ戻したとき **When** Queue by organization を見る。 **Then** 待機無効の即時選択2件が別の件数として残り、フォールバックの総数には含まれない。
- [ ] AC-024 （US-004、FR-019）**Given** LB Playground で、待機後の割当が0msだった要求と、組織枠待ちだけの要求を送ったとき **When** 応答の表示を見る。 **Then** 前者は `x-queue-status` が `queued`、待機時間0msと出る。後者はノード待ちの表示にならない。
- [ ] AC-025 （US-004、FR-017）**Given** 所属0件の全体管理者で **When** LB Playground と Endpoint Playground を開く。 **Then** 組織の選択肢に送信できる組織が出ず、送信欄の代わりに理由が出る。
- [ ] AC-026 （US-004、FR-018）**Given** 外部顧客の組織で Playground に会話・添付・システムプロンプトがあるとき **When** 再読み込み、「戻る」、サインアウト、組織の切替をそれぞれ行う。 **Then** どの場合も会話・添付・システムプロンプトは復元されない。
- [ ] AC-027 （US-003、FR-022）**Given** 容量8のノード A が100 TPS で8件実行中、容量8のノード B が20 TPS で0件のとき **When** Routing order を見る。 **Then** A が TPS の首位として出るが、見出しで TPS の比較であることが示され、次の送信先を示す表示にはならない。
- [ ] AC-028 （US-003、FR-024）**Given** 直近24時間のうち、死活の確認が無かった区間と、要求0件でも死活の確認があった区間があるとき **When** エンドポイント詳細のヘルス帯を見る。 **Then** 前者は欠測、後者は観測ありとして描かれる。

AC-001・AC-004・AC-005 は欠番（「旧IDとの対応」を参照）。

## 非機能要件

| ID | 要件 | 確認方法 |
| --- | --- | --- |
| NFR-001 | 画面に出す値は、値の正本の SPEC（ALC-001、ALC-002、MET-001）の定義と同じ試験データで一致する。 | 同じ試験データでの台帳との照合 |
| NFR-002 | 欠測を0として描かない。推移の線は欠測の区間を結ばない。 | AC-002、推移の画面確認 |
| NFR-003 | ライブ値の更新が遅れたら、UI-001/FR-010 に従って古い値と分かるように表示する。遅れとみなす時間は未決定（Q-U2-06）。 | UI-001/AC-005 |
| NFR-004 | 自動更新で、並び順や入力中の値を勝手に動かさない。 | 自動更新中の画面確認 |

## 成功基準

- SC-001　運用者が、要対応の項目から1回の操作で原因の画面へ移れる。
- SC-002　組織管理者が、自組織の待機の状況を他組織の情報なしに把握できる。

## エッジケースと既存仕様との差異

- **現行の画面**: 現行は Endpoints・Models・Statistics・History・Clients・Logs のタブで、組織別の表示がない。Overview と Queue by organization は新設。
- **組織枠待ちと待機上限**: 組織枠待ちは待機上限の対象外のため、平均待機とフォールバックに含めない（Q16、ALC-001/FR-002）。
- **待機上限0**: 待機上限0の組織でも、組織枠を得られない要求は組織枠待ちで待つ（Q4・Q16）。組織枠を得た後は、ノード待ちをせず即時選択される（ALC-002/AC-021）。その件数はフォールバックの総数に含めず、別に出す（FR-021）。

## 未決定

推測で埋めず、[GUI SPEC の未決定と監査](../../docs/business-architecture/ui-spec-audit.md)に一覧で残した。区分は Codex 席の UI 相互レビュー §5 の分類に従う。Q-U2-01・Q-U2-02 は版2で確定し、FR-015・FR-016（版3で FR-021 に置換）に移した。Q-U2-07 は版3で確定し、FR-024 に移した。

- Q-U2-03　**実測後に確定**　[NEEDS CLARIFICATION: Active requests とエンドポイントの「実行中 / スロット」の分母。モックはエンドポイントが報告するスロットを使う形だが、容量の得方は ALC-007 の Q-A7-01 で未決定（UL-08）。]
- Q-U2-04　**実測後に確定**　[NEEDS CLARIFICATION: LB Playground で全体管理者に出す候補一覧のスコア列。モックは TPS ÷（実行中＋1）だが、選択方式は O-01 で未決定（UL-09）。]
- Q-U2-05　**関係者確認が必要**　[NEEDS CLARIFICATION: Playground の実行を、どの組織の同時実行枠と待機の対象にするか。モックは選んだ内部組織の枠を消費する形だが、ALC-002 Q-A2-01・ALC-001 Q-A1-05（AL-03、O-18）で未決定（UL-10）。]
- Q-U2-06　**実測後に確定**　[NEEDS CLARIFICATION: 平均待機の計算方法（時間切れを含めるか、即時選択を除くか）と、ライブ値の遅れとみなす時間。値の正本は ALC-002・MET-001（UL-11）。]
- Q-U2-08　**関係者確認が必要**　[NEEDS CLARIFICATION: 社内の組織の Playground の会話をブラウザに保存するか、外部顧客と同じ扱い（FR-018）にするか。外部顧客の分は O-21 で確定済み（UL-13）。]

## 旧IDとの対応

| 骨子の旧ID（版 `aa36c994`） | 本書のID | 備考 |
| --- | --- | --- |
| SPEC-UI-002 AC-01 | 欠番。後継は AC-017 と NFR-001 | 骨子は「フォールバック理由別」を合否の条件に含んでいた。理由別は Q-U2-02 に、台帳との一致は NFR-001 に移した。AC-017 は組織枠待ちとノード待ちの区別と、待機順位を出さないことを確かめる |
| SPEC-UI-002 AC-02、AC-03 | AC-002、AC-003 | 番号の値を保って3桁化 |
| SPEC-UI-002 AC-04 | 欠番。後継は AC-020 | 骨子は「組織管理者にノード名・URL・他プールの規模を出さない」。版1 は U-01 の確認待ちとして外した。版3で T-1 を材料に確定し、AC-020 で確かめる |
| SPEC-UI-002 AC-05 | 欠番 | 骨子は旧画面の機能の維持・変更・廃止の判定。Requests・Usage 等の配置が未決定のため UI-001 Q-U1-03 に移した。Playground の入力（IME、最大出力トークン）は AC-015 で継承した |
| ― | AC-006〜AC-017 | モック、#1005、TEN-002 から新設 |
| ― | AC-018、AC-019、FR-015、FR-016 | 版2で新設（AL-05・AL-07 の確定） |
| ― | AC-020〜AC-028、FR-017〜FR-025 | 版3で新設（UL-12、UR-04・UR-05・UR-07・UR-10〜UR-12・UR-14） |

## 版3の変更

2026-12-14。Codex 席の UI 相互レビュー（取り込み元 `3ff034e5`）を反映した。

- **推奨で確定**: UL-12（ヘルス帯の取得元。FR-024・AC-028）。UL-06・UL-07 は版2で確定済み。UL-07 の表示は、待機無効を `Off` でなく件数で出すよう改めた（FR-021・AC-023）。
- **決定済み事項からの是正**: Playground の送信は所属する組織でだけ（UR-04。FR-017・AC-025）。基盤情報の非開示（UR-05。FR-023・AC-020）。外部顧客の会話保存の禁止を O-21 どおりに戻した（UR-07。FR-018・AC-026）。待機上限0と組織枠待ち、0ms のヘッダーの区別（UR-11。FR-019・AC-024、エッジケース）。予約を含む枠の表示（UR-12。FR-020・AC-022）。0件を分母にした警告をやめた（UR-10。FR-025・AC-021）。TPS の順を送信先と誤認させない（UR-14。FR-022・AC-027）。

## コード対応（対応表への登録）

`specs/README.md` の対応表（Codex 席 `0d33e660`）へ統合するとき、次の行の仕様欄に `[SPEC-e85ab89a](SPEC-e85ab89a/spec.md)` を加える。新しい行は作らない。

| ディレクトリ | ファイル | 備考 |
| --- | --- | --- |
| `llmlb/src/web/dashboard/src/pages` | `Dashboard.test.tsx`、`Dashboard.tsx`、`Dashboard.update-banner.test.tsx` | 運用画面 |
| `llmlb/src/web/dashboard/src/pages` | `EndpointPlayground.test.tsx`、`EndpointPlayground.tsx`、`LoadBalancerPlayground.test.tsx`、`LoadBalancerPlayground.tsx` | Playground |
| `llmlb/src/api/dashboard` | `clients.rs`、`endpoint_stats.rs`、`model_catalog.rs`、`notifications.rs`、`overview.rs`、`settings.rs` | 概況の取得 |

## 関連資料

[SPEC-5165f92f 管理画面の情報設計（UI-001）](../SPEC-5165f92f/spec.md) ／ [SPEC-b0453ec1 テナント管理・設定・監査画面（UI-003）](../SPEC-b0453ec1/spec.md) ／ [GUI SPEC の未決定と監査](../../docs/business-architecture/ui-spec-audit.md)

<!-- artifact:spec END -->
