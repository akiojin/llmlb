<!-- artifact:spec BEGIN -->

# SPEC-5165f92f　管理画面の情報設計と権限別の表示（領域ID UI-001）

| 仕様ID | 領域ID | 状態 | 版 | 段階 | コード基準 | 作成日 |
| --- | --- | --- | --- | --- | --- | --- |
| SPEC-5165f92f | SPEC-UI-001 | 下書き（to-be） | 1 | M1 | `aa36c994`（`llmlb/` ツリー `50c6c295`） | 2026-12-14 |

## 背景と範囲

管理画面（ダッシュボード）の骨格を定める。全体管理者・組織管理者が、それぞれの範囲だけを迷わず扱えるように、画面の構成、ロールごとの出し分け、組織コンテキストの切替、状態の表し方を決める。

現行の画面は、管理者と閲覧者の2値でタブを出し分けるだけで、組織の概念がない。

**材料（決定済みのものだけを使う）**

- 統合モックの現行形（[mock/index.html](../../docs/gui-refresh/mock/index.html)、版 `aa36c994`）。全体管理者8画面、組織管理者6画面、対象から開く Playground 2画面。
- オーナー決定 K-01（複数所属）、K-02（組織作成と最後の組織管理者）、K-03（組織管理者による自組織のユーザー管理）。いずれもモックに反映済み。
- TEN 本文: [SPEC-33142d58](../SPEC-33142d58/spec.md)（アカウント）と [SPEC-46feb631](../SPEC-46feb631/spec.md)（組織・所属）。

**モックの扱い**: モックの画面構成・出し分け・操作は決定材料とする。ただし、他の文書で「未決定」「オーナー確認待ち」とされた事項を、モックが画面を描くために仮の形で表している場合は、その形で確定させない。本文では未決定に残し、[GUI SPEC の未決定と監査](../../docs/business-architecture/ui-spec-audit.md)に記録した。

### 識別子

- 仕様IDは `SPEC-5165f92f` で固定する。`SPEC-UI-001` は骨子の領域IDの別名。
- 骨子 §4.23 の AC-01〜AC-06 は、番号の値を保って AC-001〜AC-006 に移した（T-4）。意味を変えたものは欠番にして新しい番号を振った。

## 対象コード

- 画面の選択: [App.tsx](../../llmlb/src/web/dashboard/src/App.tsx#L14-L96)（ハッシュで Playground・監査ログを選ぶ）
- ロールの判定: [useDashboardViewModel.ts](../../llmlb/src/web/dashboard/src/viewmodels/useDashboardViewModel.ts#L42-L44)（`admin` と `viewer` の2値）
- 本人の情報: [useAuth.tsx](../../llmlb/src/web/dashboard/src/hooks/useAuth.tsx#L7-L28)（ロールは1つ、組織を持たない）

## ユビキタス言語

- **画面**: サイドバーから開く単位。対象から開く Playground は画面に数えない。
- **組織コンテキスト**: 組織管理者・メンバーとして画面を見るときの、選択中の1つの組織。
- **出し分け**: ロールと組織コンテキストに応じて、画面・操作・値を出すか出さないかを決めること。可否の判定そのものはサーバーの認可が行う。

## ユーザーシナリオ

- US-001　全体管理者として、全組織と基盤を1つの管理画面で運用する。（AC-009、AC-012）
- US-002　組織管理者として、自組織の範囲だけを扱い、扱えない画面や操作に迷わない。（AC-001、AC-002、AC-007）
- US-003　複数の組織に所属するアカウントとして、組織を切り替え、その組織でのロールで操作する。（AC-006、AC-008、AC-010）
- US-004　運用者として、古い値・欠測・0を取り違えない。（AC-005、AC-011）

## 機能要件

| ID | 要件 | 出典 |
| --- | --- | --- |
| FR-001 | サイドバーは3群に分ける。Operate（Overview、Endpoints、Models）、Tenants（Organizations、Users、API Keys）、Administer（Audit Log、Settings）。全体管理者には8画面すべてを出す。 | モック |
| FR-002 | 組織管理者には6画面を出す。Overview、Models、Organization（単数）、Members、API Keys、Settings。Endpoints と Audit Log は出さない。 | モック、TEN-002/FR-034 |
| FR-003 | 許可されない画面はサイドバーに出さず、その URL を直接開いたときは Overview に戻す。 | モック |
| FR-004 | 権限のない操作は、無効表示にせず出さない。権限はあるが条件を満たさない操作（最後の組織管理者の解除など）は、無効表示にして理由を隣に出す。 | モック、K-02 |
| FR-005 | Playground はサイドバーに置かず、対象から開く。Endpoint Playground は全体管理者だけ、LB Playground は全体管理者と組織管理者が開ける。URL は現行の `#playground/<id>` と `#lb-playground?model=` を保つ。 | モック |
| FR-006 | 組織管理者・メンバーの画面は、選択中の組織コンテキストで表示する。所属が2件以上のアカウントにはサイドバー上部に組織の切替を出し、所属が1件のアカウントと全体管理者には出さない。選択は URL の `org` に保持する。 | K-01、TEN-002/FR-022、モック |
| FR-007 | 所属していない組織と存在しない組織を URL で指定されたときは、どちらにも同じ「This organization isn't available」と自分の所属組織の選択肢を出す。既定の組織へ黙って切り替えない。 | TEN-002/AC-032、モック |
| FR-008 | 組織を切り替えた後の画面・操作・値は、切替先の組織でのロールに従う。 | K-01、TEN-002/FR-022 |
| FR-009 | 自分の権限を下げる変更（自分の降格・所属解除・全体管理者の解除）を保存したときは、その場で編集を止め、「Sign in again」を出す。 | TEN-001/AC-008、TEN-002/AC-044、モック |
| FR-010 | 状態は次のように表す。ライブ更新の状態（Live、Paused、Update delayed）と時刻。実測の0は `0`、標本なし・未報告は `—`。空の一覧は説明と次の操作。絞り込みの該当なしは条件と「Clear Filters」。未保存の変更は保存バーと離脱時の確認。色だけで状態を伝えない。 | モック |
| FR-011 | 画面の文言は英語とする。 | モック |
| FR-012 | 明暗の2テーマを持ち、利用者が切り替えられる。動きを減らす設定の利用者には動きを止める。 | モック |
| FR-013 | 画面の出し分けは補助にとどめる。表示されない操作でも、サーバーが認可しない限り実行できない。 | K-01、TEN-002/FR-034 |

範囲外: 権限の判定そのもの（TEN-002）、各画面の内容（UI-002・UI-003）、ログインと登録の画面（TEN-001）。

## 受け入れ基準

- [ ] AC-001 （US-002、FR-002、FR-003）**Given** 組織管理者で **When** サイドバーを見る。また `#endpoints` と `#audit` を直接開く。 **Then** Endpoints と Audit Log は出ず、直接開くと Overview が表示される。
- [ ] AC-002 （US-002、FR-004）**Given** 組織管理者で **When** Models、API Keys、Settings を開く。 **Then** 「Add Endpoint」「Issue API Key」「Save Changes」は無効表示ではなく、表示されない。
- [ ] AC-005 （US-004、FR-010）**Given** ライブ更新が遅れたか、取得に失敗したとき **When** 画面を見る。 **Then** 「Update delayed」と最後に取得した時刻、「Retry」が出て、前回の値を最新の値として見せない。
- [ ] AC-006 （US-003、FR-006、FR-008）**Given** 2つの組織で組織管理者のアカウントと、1つの組織だけに所属するアカウントで **When** サイドバーを見て組織を切り替える。 **Then** 前者には切替が出て、切替後の Members はその組織の所属だけを表示する。後者と全体管理者には切替が出ない。
- [ ] AC-007 （US-002、FR-004）**Given** 組織管理者が1人だけの組織の Members で **When** その組織管理者の行を見る。 **Then** 「Only org admin」が出て、「Remove」は無効表示になる。
- [ ] AC-008 （US-003、FR-007）**Given** 組織管理者で **When** 存在しない組織の ID と、所属していない組織の ID を `org` に入れて開く。 **Then** どちらも同じ「This organization isn't available」と所属組織の選択肢が出て、組織は切り替わらない。
- [ ] AC-009 （US-001、FR-005）**Given** 全体管理者と組織管理者で **When** Online のエンドポイントの詳細と、`#playground/<id>` の直接表示を確かめる。 **Then** 全体管理者には「Open Playground」が出る。組織管理者には導線がなく、直接開くと Overview が表示される。
- [ ] AC-010 （US-003、FR-009）**Given** 組織管理者が2人いる組織で **When** 自分を Member に変えて保存する。 **Then** 編集が止まり「Sign in again」が出る。
- [ ] AC-011 （US-004、FR-010）**Given** TPS が未計測のエンドポイントと、平均待機の標本がない組織で **When** 画面を見る。 **Then** どちらも `—` で表示され、`0` と区別される。
- [ ] AC-012 （US-001、FR-001、FR-002）**Given** 全体管理者と組織管理者で **When** サイドバーを見る。 **Then** 全体管理者は8項目、組織管理者は6項目で、組織管理者の Tenants 群は「Organization」「Members」「API Keys」と表示される。

AC-003・AC-004 は欠番（「旧IDとの対応」を参照）。

## 非機能要件

| ID | 要件 | 確認方法 |
| --- | --- | --- |
| NFR-001 | 全画面をキーボードだけで操作でき、フォーカスが見える。 | 実ブラウザでの操作確認 |
| NFR-002 | 状態をアイコンと文言でも伝え、色の区別ができない利用者にも読める。 | 明暗両テーマの画面確認 |
| NFR-003 | 明暗両テーマで、全画面の表示が崩れない。 | 実ブラウザでの画面確認（両テーマ） |
| NFR-004 | 文字のコントラスト比、狭い画面の下限幅、初期表示時間の目標値は未決定（Q-U1-04）。 | ― |

## 成功基準

- SC-001　組織管理者が、他組織の存在や基盤の構成を画面から推測できない。
- SC-002　複数所属のアカウントが、今どの組織として操作しているかを常に画面で分かる。

## エッジケースと既存仕様との差異

- **現行のロール**: 現行は `admin` と `viewer` の2値で出し分ける。to-be では、システムロール（全体管理者か否か）と、組織ごとの組織ロールで出し分ける（TEN-001/FR-002）。
- **現行の閲覧者**: 現行の閲覧者は、モデル一覧を見る画面を持つ。to-be の対応先はメンバーの画面で、未決定（Q-U1-01）。
- **権限の変化**: 自分の権限が他人の操作で変わった場合の扱いは、TEN-001 の即時反映に従う。画面は次の操作でサーバーの拒否を受けて「Sign in again」を出す。

## 未決定

推測で埋めず、[GUI SPEC の未決定と監査](../../docs/business-architecture/ui-spec-audit.md)に一覧で残した。

- Q-U1-01　[NEEDS CLARIFICATION: メンバー（組織ロールが Member のアカウント）の画面。モックにメンバーの画面がない。現行の閲覧者の扱いと合わせて決める（UL-01）。]
- Q-U1-02　[NEEDS CLARIFICATION: 組織管理者に基盤の情報（エンドポイント名・状態・台数）を見せるか。モックは見せない形だが、U-01 はオーナー確認待ち（UL-02）。]
- Q-U1-03　[NEEDS CLARIFICATION: モックにない既存画面（Requests、Usage、System、Notifications）の置き場所と、旧 URL の移行。統合案 §4.1・§4.3 に案があるが、決定材料ではない（UL-03）。]
- Q-U1-04　[NEEDS CLARIFICATION: コントラスト比、狭い画面の下限幅、初期表示時間の目標値（UL-04）。]
- Q-U1-05　[NEEDS CLARIFICATION: 社内の閲覧専用の運用担当ロールを設けるか（O-17、UL-05）。]

## 旧IDとの対応

| 骨子の旧ID（版 `aa36c994`） | 本書のID | 備考 |
| --- | --- | --- |
| SPEC-UI-001 AC-01、AC-02、AC-05、AC-06 | AC-001、AC-002、AC-005、AC-006 | 番号の値を保って3桁化 |
| SPEC-UI-001 AC-03 | 欠番 | 骨子は「旧 URL が新しい画面へ移行される」。移行表が決定材料にないため Q-U1-03 に移した |
| SPEC-UI-001 AC-04 | 欠番 | 骨子は「明暗テーマ・狭い画面で崩れない」。狭い画面の基準値が未決定のため、明暗テーマは NFR-003、狭い画面は Q-U1-04 に分けた |
| ― | AC-007〜AC-012 | モック、K-02、TEN-002 から新設 |

## コード対応（対応表への登録）

`specs/README.md` の対応表（Codex 席 `0d33e660`）へ統合するとき、次の行の仕様欄に `[SPEC-5165f92f](SPEC-5165f92f/spec.md)` を加える。新しい行は作らない。

| ディレクトリ | ファイル | 備考 |
| --- | --- | --- |
| `llmlb/src/web/dashboard/src` | `App.tsx`、`App.test.tsx`、`main.tsx` | 画面の選択と URL |
| `llmlb/src/web/dashboard/src/hooks` | `useAuth.tsx` | 本人・ロール・組織コンテキスト |
| `llmlb/src/web/dashboard/src/viewmodels` | `dashboardResourceCoverage.test.tsx`、`useDashboardDataViewModel.activity.test.tsx`、`useDashboardDataViewModel.ts`、`useDashboardViewModel.ts` | ロールによる出し分け |

## 関連資料

[SPEC-e85ab89a 運用画面（UI-002）](../SPEC-e85ab89a/spec.md) ／ [SPEC-b0453ec1 テナント管理・設定・監査画面（UI-003）](../SPEC-b0453ec1/spec.md) ／ [GUI 統合案](../../docs/gui-refresh/design-proposal.md) ／ [GUI SPEC の未決定と監査](../../docs/business-architecture/ui-spec-audit.md)

<!-- artifact:spec END -->
