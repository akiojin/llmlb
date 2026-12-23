<!-- artifact:spec BEGIN -->

# SPEC-0287c2d1　推論プロキシの受付・転送・再試行

| 仕様ID | 状態 | 版 | コード基準 | 作成日 |
| --- | --- | --- | --- | --- |
| SPEC-0287c2d1 | 下書き（as-is） | 3 | `b2b0dff7` | 2026-12-13 |

## 背景と範囲

API利用者が、指定したモデルと入力に対してどの経路で応答を受け取るかを記録する。対象は公開推論APIとモデル参照。ノード順位と待機条件は配分仕様、ブラウザからの実行はPlayground仕様を参照する。

## 対象コード

- `llmlb/src/` の [api/router/inference.rs](../../llmlb/src/api/router/inference.rs) から `api/openai/`、`api/anthropic.rs`、`api/responses.rs`、`api/images.rs`、`api/audio.rs` への経路を扱う。
- [api/proxy.rs](../../llmlb/src/api/proxy.rs) の転送・再試行、`api/openai/catalog.rs` の公開一覧、`db/request_history.rs` の記録が対象。`cloud_metrics.rs` と `db/cloud_metrics.rs` のクラウド日次計測・出力、`llmlb/migrations/` の履歴初期化も含む。管理APIの権限は [SPEC-30cb8020](../SPEC-30cb8020/spec.md) を参照。

ファイル別の対応と他の仕様との重なりは[コード → SPEC 対応表](../README.md#spec-map)を参照。

## ユビキタス言語・主要エンティティ

- 要求はクライアントからの1回の呼出し。試行は1台への転送1回。複数の試行が一つの要求に属し得る。
- 公開モデル名、正規名、接続先のモデル名は異なる場合がある。登録済みでも提供可能とは限らない。
- ストリームでは上流の応答開始と最後の出力の受信が別の時点になる。

## ユーザーシナリオと受け入れシナリオ

- US-001　API利用者として、許可されたAPIでモデルを確認し対話や埋め込みを実行する。（AC-001、AC-002、AC-003、AC-004、AC-010）
- US-002　互換APIの利用者として、画像、音声、Responses、Messages を利用する。（AC-005、AC-006）
- US-003　運用者として、エラー応答、再試行と記録の差を見分ける。（AC-007、AC-008、AC-009、AC-011、AC-012、AC-013）

## 機能要件

| ID | 現行の振る舞い | コード上の根拠 |
| --- | --- | --- |
| FR-001 | `GET /v1/models` と`GET /v1/models/{model_id}`にはモデル参照、推論POSTには推論権限が要る。一覧は登録モデルとオンライン先の情報を集める。組織フィルターはない。 | [inference.rs L15](../../llmlb/src/api/router/inference.rs#L15-L80)、[catalog.rs L92](../../llmlb/src/api/openai/catalog.rs#L92-L132) |
| FR-002 | `/v1/chat/completions` と `/v1/completions` は文字列の model が必要。`/v1/embeddings` は省略・空文字等で設定の既定名（未設定時 nomic-embed-text-v1.5）を選択に使い、非ストリームで転送する。 | [openai.rs L151](../../llmlb/src/api/openai.rs#L151-L198)、[openai.rs L254](../../llmlb/src/api/openai.rs#L254-L322)、[config.rs L80](../../llmlb/src/config.rs#L80-L88) |
| FR-003 | この3経路は openai:、google:、anthropic: （互換表記 ahtnorpic: も受理）の接頭辞と空でないモデル名があれば、ローカル候補を選ぶ前にクラウド経路へ分岐する。ローカルの混雑がこの分岐の条件になることはない。 | [cloud.rs L20](../../llmlb/src/api/openai/cloud.rs#L20-L38)、[proxy_post.rs L54](../../llmlb/src/api/openai/proxy_post.rs#L54-L91) |
| FR-004 | Chatでは登録モデルのテキスト生成能力と必要な画像入力能力も検査する。ローカルでは入力名で見つからなければ正規名も検索。提供先も登録もなければ404。登録済みで対応候補がない場合は503（no_capable_nodes）。画像入力を含む場合は画像入力対応を要求する。 転送時には接続先ごとのモデル名へ書き換え、埋め込みの既定名も補う。ストリームでは include_usage が未指定なら通常trueを補う。 | [openai.rs L159](../../llmlb/src/api/openai.rs#L159-L184)、[proxy_post.rs L69](../../llmlb/src/api/openai/proxy_post.rs#L69-L164)、[openai_util.rs L333](../../llmlb/src/api/openai_util.rs#L333-L342)、[proxy_post.rs L269](../../llmlb/src/api/openai/proxy_post.rs#L269-L308) |
| FR-005 | 3経路は順位順に初回を含め最大3候補を試す。送信失敗、実行権取得失敗、上流429・5xx、応答解析失敗では残候補へ進み得る。他の上流4xxで別ノードへ移らない。 | [proxy.rs L128](../../llmlb/src/api/proxy.rs#L128-L205)、[proxy_post.rs L167](../../llmlb/src/api/openai/proxy_post.rs#L167-L230) |
| FR-006 | 非ストリーム時の上流非2xxは502のエラー応答へ変換。ストリーム要求で上流が非2xxなら上流ステータスと本文を使う。再試行が尽きると最終試行の結果を返し、ストリーム2xx開始後は再試行しない。 | [proxy_post.rs L194](../../llmlb/src/api/openai/proxy_post.rs#L194-L212)、[proxy_post.rs L450](../../llmlb/src/api/openai/proxy_post.rs#L450-L590) |
| FR-007 | `/v1/responses` はモデル指定を検査し、単一の提供先を選ぶ。`/v1/messages` は対応するAnthropicクラウド指定を分岐し、それ以外はローカルでOpenAI形式への変換と応答の変換を行う。いずれもローカルで3候補を巡回しない。 | [responses.rs L98](../../llmlb/src/api/responses.rs#L98-L158)、[anthropic.rs L82](../../llmlb/src/api/anthropic.rs#L82-L122)、[anthropic.rs L313](../../llmlb/src/api/anthropic.rs#L313-L384) |
| FR-008 | `/v1/images/generations`、`/v1/images/edits`、`/v1/images/variations` は画像生成APIとモデル、次にモデルと画像生成能力の一致を調べる。登録先が全て停止中なら別モデルへ流さない。未登録時には画像生成能力だけで候補を選ぶ分岐もある。 | [inference.rs L23](../../llmlb/src/api/router/inference.rs#L23-L30)、[images.rs L233](../../llmlb/src/api/images.rs#L233-L272)、[images.rs L409](../../llmlb/src/api/images.rs#L409-L424)、[images.rs L676](../../llmlb/src/api/images.rs#L676-L692) |
| FR-009 | `/v1/audio/transcriptions` と `/v1/audio/speech` はそれぞれ文字起こし・音声合成能力を持つオンライン先の先頭を選ぶ。該当先がなければサービス利用不可となる。 | [audio.rs L169](../../llmlb/src/api/audio.rs#L169-L205)、[audio.rs L321](../../llmlb/src/api/audio.rs#L321-L330)、[audio.rs L446](../../llmlb/src/api/audio.rs#L446-L456) |
| FR-010 | 推論履歴はキーID・トークン量を持ち得る。OpenAI系の試行ごとの保存、ストリーム2xx開始時の履歴作成、終端時の負荷・統計更新は別々に進む。OpenAI系の履歴IDとUTC時刻は履歴行の生成時に付く。ストリームでは完走前にも記録され、接続先の日次統計にはサーバーの現地日付を使う。本文中の一部データは置換されるが通常の文章は残る。 | [protocol.rs L63](../../llmlb/src/common/protocol.rs#L63-L103)、[proxy_post.rs L223](../../llmlb/src/api/openai/proxy_post.rs#L223-L230)、[proxy_post.rs L412](../../llmlb/src/api/openai/proxy_post.rs#L412-L449)、[proxy.rs L436](../../llmlb/src/api/proxy.rs#L436-L483)、[openai_util.rs L206](../../llmlb/src/api/openai_util.rs#L206-L248)、[履歴行の生成](../../llmlb/src/common/protocol.rs#L387-L421)、[日次統計](../../llmlb/src/api/proxy.rs#L605-L624) |
| FR-011 | クラウド転送ではプロバイダー別のPrometheus指標と、UTC日別のDB集計は別経路。後者はOpenAI系とMessagesでステータスと遅延を非同期記録し、転送エラー時に502を記録する分岐もある。日別出力はJSONまたはCSV。2xxを成功とし、件数・平均・p95を返す。集計期間は当日を含む1〜90日、既定90日。組織別の台帳ではない。 | [OpenAI系](../../llmlb/src/api/openai/cloud.rs#L84-L123)、[Messages](../../llmlb/src/api/anthropic.rs#L169-L212)、[計測と記録](../../llmlb/src/cloud_metrics.rs#L39-L100)、[日別出力](../../llmlb/src/cloud_metrics.rs#L122-L185)、[集計](../../llmlb/src/db/cloud_metrics.rs#L73-L125)、[計測表](../../llmlb/migrations/031_add_cloud_request_metrics.sql#L5-L14) |
| FR-012 | DB移行028の初回適用は要求履歴と接続先の日次統計を消し、接続先の累計・成功・失敗件数を0にする。保持日数による定期削除とは別。 | [移行実行](../../llmlb/src/db/migrations.rs#L209-L220)、[初期化対象](../../llmlb/migrations/028_reset_dashboard_operational_metrics.sql#L1-L11) |

## 受け入れ基準

現行の再現条件を示す。チェック欄は実行結果の記入用で、制約・欠陥を将来も維持する合意を意味しない。

- [ ] AC-001 （US-001、FR-001）**Given** モデル参照だけが許可されたキーで **When** 一覧取得後にChatを要求する。 **Then** 一覧を参照できても推論は許可されない。
- [ ] AC-002 （US-001、FR-002）**Given** 既定モデルの設定がなく **When** Embeddingsでモデル名を省略する。 **Then** nomic-embed-text-v1.5 を選択に用いる。Chatの同じ省略は検証エラーとなる。
- [ ] AC-003 （US-001、FR-003、FR-004）**Given** ローカル用とクラウド用のモデル指定があり **When** それぞれChatを送る。 **Then** クラウド指定だけが対応プロバイダーの経路に入る。
- [ ] AC-004 （US-001、FR-004）**Given** ローカルにオンライン提供先がなく **When** 未登録名と登録済み名でChatを別々に呼ぶ。 **Then** 前者は404、後者は対応候補なしで503となる。
- [ ] AC-005 （US-002、FR-007）**Given** 対応するローカルモデルがあり **When** ResponsesとMessagesを成功させる。 **Then** 各1台に転送され、各公開APIの形式で受け取る。
- [ ] AC-006 （US-002、FR-008、FR-009）**Given** 別の画像提供先がオンラインでも指定モデルの登録先が全停止し **When** そのモデルの画像生成を要求する。 **Then** 能力だけで別ノードへ送らない。音声APIでは各音声能力で選択する。
- [ ] AC-007 （US-003、FR-005、FR-006）**Given** ローカルChatの候補が4台あり **When** 最初の3台が順に429を返す。 **Then** 4台目には進まず、非ストリームなら502、ストリーム指定なら最終429となる。
- [ ] AC-008 （US-003、FR-005、FR-006）**Given** 2台目が利用可能でも **When** 先頭が400を返す。 **Then** 2台目を試さない。非ストリームの外向き応答は502となる。
- [ ] AC-009 （US-003、FR-006、FR-010、NFR-002）**Given** ストリームが2xxで始まり **When** 出力途中で上流が停止する。 **Then** 別ノードへ送り直さず、開始時の履歴だけでは完走を判断できない。
- [ ] AC-010 （US-001、FR-002、NFR-001）**Given** 認証済みで推論本文の上限が20 MiBのとき、 **When** 上限を超えるJSONを対象のChat経路へ渡す。 **Then** 本文の読取りが拒否され、転送先での実行に進まない。
- [ ] AC-011 （US-003、FR-010、NFR-003）**Given** 履歴の削除処理が既定設定で稼働し、 **When** 保持期間を超えた記録の削除周期を経る。 **Then** 古い記録は履歴の取得対象から外れる。
- [ ] AC-012 （US-003、FR-011）**Given** 同一UTC日・同一プロバイダーに200と502が1件ずつ記録され **When** 対象日のクラウド日別集計を取得する。 **Then** 要求2件、成功1件、エラー1件となる。実行組織の内訳はない。
- [ ] AC-013 （US-003、FR-012）**Given** 履歴と日次統計がある移行028適用前のDBで **When** 028を適用する。 **Then** 両表の行は消え、接続先の件数は0となる。登録済み接続先は残る。

## 非機能要件

| ID | 観測できる制約・確認範囲 | 根拠 |
| --- | --- | --- |
| NFR-001 | 公開推論ルーターの本文上限は20 MiB。個別の入力形式による検査もある。 | [router.rs L16](../../llmlb/src/api/router.rs#L16-L17)、[inference.rs L16](../../llmlb/src/api/router/inference.rs#L16-L60) |
| NFR-002 | 共通転送で非ストリームは接続先の推論タイムアウトを用いる。ストリームの無応答上限はローカル・クラウドとも120秒。生成全体の一律120秒制限を意味しない。 | [proxy.rs L32](../../llmlb/src/api/proxy.rs#L32-L36)、[proxy.rs L211](../../llmlb/src/api/proxy.rs#L211-L218)、[proxy.rs L733](../../llmlb/src/api/proxy.rs#L733-L752) |
| NFR-003 | 履歴は非同期保存で、既定の保持期間は7日。起動時と既定1時間周期で削除を試み、保持日数が0以下なら無効。履歴の記録成功は応答完了の条件に含まれない。 | [proxy.rs L594](../../llmlb/src/api/proxy.rs#L594-L603)、[request_history.rs L749](../../llmlb/src/db/request_history.rs#L749-L780) |

## 成功基準

- SC-001　同一入力でも経路ごとの候補数・再送有無・最終HTTP状態を区別して記録できる。
- SC-002　試行数、応答開始、ストリーム完走を独立に照合できる。

## エッジケースと既存仕様との差異

- [#1005](https://github.com/akiojin/llmlb/issues/1005#issuecomment-7354990181) と [#1011](https://github.com/akiojin/llmlb/issues/1011) は混雑によるエラー終了を避ける仕様。現行では全候補が混雑拒否した場合にFR-006の失敗が利用者に届く。両評価書の「最後の失敗」は上流ステータスを常にそのまま返す意味ではない。
- [#947](https://github.com/akiojin/llmlb/issues/947#issuecomment-6534004215) が求める受付時の利用組織・本人・論理要求IDと試行を結ぶ永続集計はこの履歴では成立しない。計測値がない応答もある。

## 未決定

> **[統合後の判断](../README.md#observed-questions)**（下記の設問は第3版当時の原文）　Q-01は接続維持の実測（O-03）、Q-02は本文保存と転送の個別確認（O-11・13）が残る。
>
> [2026-12-16 本人決定](../README.md#owner-20261216)により、将来のVPN経由の顧客TLSはllmlb自身で終端する。これは入口の決定であり、クラウドプロキシへの転送許可や本文保存を伴わない。削除済みIDの無期限保持は監査ログに限る。[SEC-002とDATA-001](../../docs/interviews/decision-materials.md)の境界は決定済み・本文化待ち。

- Q-01　[NEEDS CLARIFICATION: 全候補の混雑拒否が続くとき、未実行と判断する条件と接続維持の限界をどう定めるか。]
- Q-02　[NEEDS CLARIFICATION: 本文の保存を例外的に認める承認者と保持期限は何か。別に、クラウド転送を提供する組織と許可手続をどう決めるか。]

## 関連資料

[仕様索引](../README.md) ／ [SPEC-93f145d3 エンドポイント選択・キュー・配分制御](../SPEC-93f145d3/spec.md) ／ [SPEC-30cb8020 認証・アカウント・APIキーと組織の扱い](../SPEC-30cb8020/spec.md) ／ [SPEC-f9a001de Endpoint／Load Balancer Playground](../SPEC-f9a001de/spec.md) ／ [SPEC-f8f85227 監査ログの記録・検索・検証](../SPEC-f8f85227/spec.md)。両席の評価との対応は B-02、B-11、B-13、B-17／G-10、G-13、G-19、X-04。

<!-- artifact:spec END -->
