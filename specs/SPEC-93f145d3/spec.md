<!-- artifact:spec BEGIN -->

# SPEC-93f145d3　エンドポイント選択・キュー・配分制御

| 仕様ID | 状態 | 版 | コード基準 | 作成日 |
| --- | --- | --- | --- | --- |
| SPEC-93f145d3 | 下書き（as-is） | 3 | `b2b0dff7` | 2026-12-13 |

## 背景と範囲

利用者が待たされる条件、負荷が高い場合の配分、運用者に見える件数を定義する。実行時間や顧客別の保証枠は現行の契約に含まれない。

## 対象コード

- `llmlb/src/` の [api/proxy.rs](../../llmlb/src/api/proxy.rs) と各推論ハンドラーで待機の有無を判定し、[balancer/manager.rs](../../llmlb/src/balancer/manager.rs)、`balancer/lease.rs`、`balancer/activity.rs` の選択・実行・計数を追う。
- `registry/endpoints.rs`、`health/endpoint_checker.rs`、`db/endpoints.rs` は候補の状態変化、`inference_gate.rs` と `update/apply.rs` は更新時の受付停止に限る。
- `main.rs`、`server.rs`、`shutdown.rs` は通常の受付開始と停止を扱う。別プロセスへの実行枠の引継ぎはない。

ファイル別の対応と他の仕様との重なりは[コード → SPEC 対応表](../README.md#spec-map)を参照。

## ユビキタス言語・主要エンティティ

- 候補は実行先として選べるエンドポイント。待機者はノードの空き通知を待つ要求。実行中件数はllmlbがその先に割り当てて追跡中の件数。
- TPSは出力トークン数を所要秒数で割った値。実効スコアはその平滑値を実行中件数に応じて割り引いた値。

## ユーザーシナリオと受け入れシナリオ

- US-001　推論利用者として、モデルに対応する候補と混雑時の動作を把握する。（AC-001、AC-002、AC-003、AC-004、AC-005、AC-006、AC-007、AC-012）
- US-002　運用者として、実行中・待機中・故障・更新中を区別する。（AC-008、AC-009、AC-010、AC-011、AC-013）

## 機能要件

| ID | 現行の振る舞い | コード上の根拠 |
| --- | --- | --- |
| FR-001 | ローカルではモデル名に合うOnlineの候補を抽出する。必要に応じて対応APIも条件になる。顧客、専有プール、優先度の区別はない。 | [endpoints.rs L237](../../llmlb/src/registry/endpoints.rs#L237-L296)、[proxy.rs L170](../../llmlb/src/api/proxy.rs#L170-L205) |
| FR-002 | モデルとAPI種別のTPSを実行中件数＋1で割り、降順で選ぶ。同点はエンドポイント間で巡回。未計測またはモデル指定で種別がなければTPSは0。TPSの指数移動平均は新しい測定値の重み0.2。 | [manager.rs L285](../../llmlb/src/balancer/manager.rs#L285-L308)、[manager.rs L370](../../llmlb/src/balancer/manager.rs#L370-L407)、[manager.rs L1041](../../llmlb/src/balancer/manager.rs#L1041-L1046)、[types.rs L86](../../llmlb/src/balancer/types.rs#L86-L100) |
| FR-003 | ローカルのResponsesとMessagesは、同じモデルを提供するOnlineの接続先に実行中0件または負荷情報未登録のものがあれば待機を省く。この空き判定にはAPI種別を使わない。空きがなければ待機処理に進む。待機の有無にかかわらず、その後でモデル・API種別に応じて通常のTPS順位で選ぶ。空いていた先に固定しない。 | [responses.rs L143](../../llmlb/src/api/responses.rs#L143-L157)、[anthropic.rs L332](../../llmlb/src/api/anthropic.rs#L332-L380)、[proxy.rs L66](../../llmlb/src/api/proxy.rs#L66-L125)、[manager.rs L474](../../llmlb/src/balancer/manager.rs#L474-L486)、[モデル名と状態](../../llmlb/src/registry/endpoints.rs#L237-L265)、[選択時の引数](../../llmlb/src/balancer/manager.rs#L939-L947) |
| FR-004 | 全モデル共通の上限は100件。入列時に上限を超えた要求は待たず選択へ進む。入列できた場合は空きを再確認し、既に空いていれば復帰。待つ場合も通知か5秒の経過で復帰する。待機自体の終了は混雑エラーを作らない。 | [proxy.rs L38](../../llmlb/src/api/proxy.rs#L38-L49)、[proxy.rs L67](../../llmlb/src/api/proxy.rs#L67-L96)、[manager.rs L523](../../llmlb/src/balancer/manager.rs#L523-L546) |
| FR-005 | 待機を経た場合は通知・時間切れのどちらも経過時間を保持する。対応する応答では x-queue-status が queued、x-queue-wait-ms が経過ミリ秒。最初から空き、または満員ならこの待機情報を付けない。待機理由と順位は返さない。 | [proxy.rs L67](../../llmlb/src/api/proxy.rs#L67-L96)、[responses.rs L85](../../llmlb/src/api/responses.rs#L85-L95)、[responses.rs L355](../../llmlb/src/api/responses.rs#L355-L376)、[anthropic.rs L696](../../llmlb/src/api/anthropic.rs#L696-L707)、[anthropic.rs L910](../../llmlb/src/api/anthropic.rs#L910-L920) |
| FR-006 | Chat・Completions・Embeddingsは候補列を直ちに取得。画像と音声も独自に選択する。これらはFR-004の待ち列を通らない。 | [proxy_post.rs L108](../../llmlb/src/api/openai/proxy_post.rs#L108-L132)、[proxy.rs L148](../../llmlb/src/api/proxy.rs#L148-L205)、[images.rs L233](../../llmlb/src/api/images.rs#L233-L272)、[audio.rs L169](../../llmlb/src/api/audio.rs#L169-L200) |
| FR-007 | 共通の実行追跡では開始時に件数を増やし、通常完了か実行権の破棄で解放を試みる。待機と実行は別計数。活動表示の待機合計は全体値で、個別ノードの待機値は0。 | [manager.rs L99](../../llmlb/src/balancer/manager.rs#L99-L135)、[manager.rs L554](../../llmlb/src/balancer/manager.rs#L554-L577)、[lease.rs L42](../../llmlb/src/balancer/lease.rs#L42-L99) |
| FR-008 | OpenAI系で非成功応答等を失敗として記録すると、Onlineから初回でError、同一先で連続失敗が2に達するとOfflineになり得る。成功は推論失敗の連続数を消し、状態の回復は死活監視が担う。 | [proxy_post.rs L526](../../llmlb/src/api/openai/proxy_post.rs#L526-L547)、[proxy.rs L634](../../llmlb/src/api/proxy.rs#L634-L653)、[endpoints.rs L24](../../llmlb/src/registry/endpoints.rs#L24)、[endpoints.rs L415](../../llmlb/src/registry/endpoints.rs#L415-L458)、[endpoint_checker.rs L296](../../llmlb/src/health/endpoint_checker.rs#L296-L314) |
| FR-009 | 本体更新の受付停止中は対象の新規推論に503を返す。処理中の完了待ちと強制中断がある。ノード混雑や組織の契約枠とは別の制御。 | [inference.rs L40](../../llmlb/src/api/router/inference.rs#L40-L60)、[inference_gate.rs L52](../../llmlb/src/inference_gate.rs#L52-L81)、[inference_gate.rs L177](../../llmlb/src/inference_gate.rs#L177-L230) |
| FR-010 | 起動時の初期化後に待受を開始。アドレス使用中は5秒を期限に100ミリ秒間隔で再試行する。Ctrl+C、UnixのSIGTERM、内部の終了要求のいずれかでHTTPサーバーの通常終了を開始する。更新時の強制中断とは別。 | [起動](../../llmlb/src/main.rs#L181-L192)、[待受と終了](../../llmlb/src/server.rs#L8-L65)、[再試行](../../llmlb/src/server.rs#L68-L92)、[終了通知](../../llmlb/src/shutdown.rs#L27-L45) |

## 受け入れ基準

現行の再現条件を示す。チェック欄は実行結果の記入用で、制約・欠陥を将来も維持する合意を意味しない。

- [ ] AC-001 （US-001、FR-001、FR-002）**Given** 同じモデルとAPIのAが100 TPSで実行中2件、Bが20 TPSで0件のとき、 **When** 通常の順位を比較する。 **Then** Aの約33.3がBの20を上回る。空き件数だけで決まらない。
- [ ] AC-002 （US-001、FR-002）**Given** 同じ候補の全てが未計測で **When** 同点のまま選択を繰り返す。 **Then** 組織に関係なくノードの巡回順が使われる。
- [ ] AC-003 （US-001、FR-003、FR-005）**Given** 空きがある状態で **When** ローカルResponsesを成功させる。 **Then** 待機せず、この処理由来の待機ヘッダーが付かない。
- [ ] AC-004 （US-001、FR-004、FR-005）**Given** 全候補が処理中で待機者99件のとき、 **When** さらに1件が入列し5秒間通知が来ない。 **Then** 時間切れ後も選択へ進み、正常なResponses応答に待機時間が付く。
- [ ] AC-005 （US-001、FR-004、FR-005）**Given** 待機者が既に100件で **When** さらにMessagesのローカル要求が来る。 **Then** 入列せずに選択を試み、待機情報を付けない。
- [ ] AC-006 （US-001、FR-003、FR-004、FR-005、NFR-001）**Given** 全候補が処理中で **When** 待機中に空き通知を受ける。 **Then** 候補を選び直す。通知だけでは特定ノードへの実行権は保証されない。
- [ ] AC-007 （US-001、FR-006）**Given** 対応先が全て処理中でも **When** Chat、画像生成、音声合成を個別に呼ぶ。 **Then** この5秒待ちの対象にならない。
- [ ] AC-008 （US-002、FR-007、NFR-003）**Given** 共通の実行追跡でストリームを開始し **When** 出力開始と完了時の活動を比較する。 **Then** 開始時には実行中で、通常完了後は解放される。個別の待機値は0のまま。
- [ ] AC-009 （US-002、FR-008、NFR-002）**Given** オンライン先で非成功応答が記録され **When** 状態遷移が反映される。 **Then** Errorでも通常候補から外れる。全顧客の停止は導けない。
- [ ] AC-010 （US-002、FR-009）**Given** 本体更新で受付停止中に **When** 対象推論を送る。 **Then** 混雑待機には進まず503となる。
- [ ] AC-011 （US-002、FR-007、NFR-003）**Given** 非同期実行環境が稼働したまま **When** 共通の実行権が明示完了なしに破棄される。 **Then** 解放処理が起動される。環境の終了をまたいだ復旧は対象外。
- [ ] AC-012 （US-001、FR-001、FR-003）**Given** 同じモデルのOnlineの接続先で、対象APIに非対応の1台だけが空き、対応する1台は処理中のとき **When** 待機要否を判定する。 **Then** 空きありとして待機を省く。転送候補は別に判定する。
- [ ] AC-013 （US-002、FR-009、FR-010、NFR-003）**Given** 新たな実行のない待受中に **When** 内部の終了要求を受け取る。 **Then** HTTPの終了処理に進む。更新の適用や他サーバーへの実行枠移管は行わない。

## 非機能要件

| ID | 観測できる制約・確認範囲 | 根拠 |
| --- | --- | --- |
| NFR-001 | 待機数と通知は単一プロセス内の共通状態。通知は待機者を一斉に起こす。待機処理の破棄時はカウンターを戻す。永続順序・FIFO・顧客別の公平性は保証されない。 | [manager.rs L42](../../llmlb/src/balancer/manager.rs#L42-L74)、[manager.rs L523](../../llmlb/src/balancer/manager.rs#L523-L546)、[manager.rs L610](../../llmlb/src/balancer/manager.rs#L610-L618) |
| NFR-002 | 死活確認は起動時に並列、その後は逐次。全体の既定30秒は設定可能。ノード別の保存値から定期巡回を個別に刻む処理は確認できない。死活確認の履歴はUTCの確認時刻・成否・前後の状態等を保存し、30日より古い行を削除対象とする。推論要求の成功率とは母集団が異なる。 | [bootstrap.rs L108](../../llmlb/src/bootstrap.rs#L108-L114)、[endpoint_checker.rs L96](../../llmlb/src/health/endpoint_checker.rs#L96-L148)、[endpoints.rs L656](../../llmlb/src/db/endpoints.rs#L656-L667)、[確認結果の記録](../../llmlb/src/health/endpoint_checker.rs#L381-L393)、[履歴の取得と削除](../../llmlb/src/db/endpoints.rs#L566-L598) |
| NFR-003 | 実行権の破棄は非同期実行環境が必要。再起動をまたぐ実行中件数の保存・復元を保証しない。 | [lease.rs L72](../../llmlb/src/balancer/lease.rs#L72-L99) |

## 成功基準

- SC-001　待機なし、通知、時間切れ、満員の4条件で経過時間の有無を説明できる。
- SC-002　同点の巡回と待機の順序を区別し、成功・失敗・更新による候補数の変化を照合できる。

## エッジケースと既存仕様との差異

- [#1005](https://github.com/akiojin/llmlb/issues/1005#issuecomment-7354990181)・[#1011](https://github.com/akiojin/llmlb/issues/1011) は全体既定120秒（0〜600）と100件（0〜10,000）、組織別上書き・継承、0で待機無効、範囲外保存拒否、次の要求から適用を定める。現行の5秒・100件は固定で、保存操作・全体管理者限定・変更監査は存在しない。
- 同仕様の全体と組織の二重制限、組織枠の期限なし待機、組織間1件ずつ・組織内FIFO、切断時の即時除去、全推論への統一、最も空いている許可先への切替、組織別待機数・平均待機時間・フォールバック回数は現行機能として保証できない。待機処理の破棄とクライアント切断の検出時刻は同義ではない。
- [#937](https://github.com/akiojin/llmlb/issues/937) のノード別活動表示には待機欄があるが、個別ノードへ割り当てられた待機列の実数を示さない。
- 候補がない場合と全候補が実行中の場合は別の状態。登録済みでOnlineの提供先がゼロの場合も[空きなし判定](../../llmlb/src/balancer/manager.rs#L474-L486)になり、単一候補の経路では待ってから選択不能になることがある。

## 未決定

> **[統合後の判断](../README.md#observed-questions)**（下記の設問は第3版当時の原文）　Q-03ではK超過の一時実行を認めない（O-07）。Kの値、Q-04の保証範囲と優先規則、Q-05の選択方式には確認・実測が残る。

- Q-03　[NEEDS CLARIFICATION: 論理要求単位の同時実行を前提に、プランごとの枠数Kとモデル別の重みをどう決めるか。]
- Q-04　[NEEDS CLARIFICATION: 専有・共有の許可範囲、CCS優先と公平利用をどの容量に適用するか。]
- Q-05　[NEEDS CLARIFICATION: ノードごとの実効容量と混雑の基準を何で測り、異種ノードの通常選択と即時選択をどう比較するか。]

## 関連資料

[仕様索引](../README.md) ／ [SPEC-0287c2d1 推論プロキシの受付・転送・再試行](../SPEC-0287c2d1/spec.md) ／ [SPEC-6d1e2454 Dashboard の監視・管理画面](../SPEC-6d1e2454/spec.md) ／ [SPEC-f9a001de Endpoint／Load Balancer Playground](../SPEC-f9a001de/spec.md)。両席の評価との対応は B-08〜B-16、B-19〜B-22／G-03、G-04、G-08、G-09、G-14、G-17、G-19。

<!-- artifact:spec END -->
