<!-- artifact:spec BEGIN -->

# SPEC-f9a001de　Endpoint／Load Balancer Playground

| 仕様ID | 状態 | 版 | コード基準 | 作成日 |
| --- | --- | --- | --- | --- |
| SPEC-f9a001de | 下書き（as-is） | 3 | `b2b0dff7` | 2026-12-13 |

## 背景と範囲

ブラウザから特定の接続先で試す操作と、ロードバランサーを経由して試す操作を区別する。どちらも実際の推論を行う。画面上でコピーするコマンドとブラウザの送信先も区別する。

## 対象コード

- `llmlb/src/web/dashboard/src/` の [pages/EndpointPlayground.tsx](../../llmlb/src/web/dashboard/src/pages/EndpointPlayground.tsx)、[pages/LoadBalancerPlayground.tsx](../../llmlb/src/web/dashboard/src/pages/LoadBalancerPlayground.tsx)、両画面の `viewmodels/`、`hooks/usePlayground.ts`、`components/playground/`、`lib/reasoning.ts` の応答分離と `lib/api/` の送信経路を扱う。
- `llmlb/src/api/router/` の `endpoints.rs` と `dashboard.rs` で直接指定とLB経由を区別する。ブラウザーのLoad Testと比較するため、画面とは独立した `llmlb/src/api/benchmarks.rs` のTPS測定も扱う。

ファイル別の対応と他の仕様との重なりは[コード → SPEC 対応表](../README.md#spec-map)を参照。

## ユビキタス言語・主要エンティティ

- Endpoint Playgroundは指定したエンドポイントのモデルを使う画面。LB Playgroundは共通のモデル一覧を使う画面。
- 会話は画面で保持するメッセージ列。配分結果はLBの実行に対応する要求履歴から再集計した接続先別の表示。

## ユーザーシナリオと受け入れシナリオ

- US-001　利用者として、指定した1台でモデルの応答を確認する。（AC-001、AC-002、AC-003、AC-010）
- US-002　利用者として、LB経由の会話や画像生成を試し、どこで処理されたかを確認する。（AC-004、AC-005、AC-006、AC-007、AC-011）
- US-003　管理者として、LBのLoad TestとサーバーのTPS測定の権限・進捗・成否を区別する。（AC-008、AC-009、AC-012、AC-013）

## 機能要件

| ID | 現行の振る舞い | コード上の根拠 |
| --- | --- | --- |
| FR-001 | #playground/接続先ID で指定先のモデルを取得し、初期状態は先頭を選ぶ。取得失敗を通知。URL未設定時には警告し、接続先向けcURLのコピーを無効にする。戻るとDashboardへ移る。 | [App.tsx L14](../../llmlb/src/web/dashboard/src/App.tsx#L14-L48)、[EndpointPlayground.tsx L89](../../llmlb/src/web/dashboard/src/pages/EndpointPlayground.tsx#L89-L109)、[EndpointPlayground.tsx L186](../../llmlb/src/web/dashboard/src/pages/EndpointPlayground.tsx#L186-L192)、[useEndpointPlaygroundViewModel.ts L77](../../llmlb/src/web/dashboard/src/viewmodels/useEndpointPlaygroundViewModel.ts#L77-L113) |
| FR-002 | 直接指定は `/api/endpoints/{id}/chat/completions` または `/api/endpoints/{id}/images/generations` 経由で送信。表示用cURLは接続先のURLを使う。対象のブラウザ用プロキシはJWTと変更必須解除を求める。この転送ルートにはAdmin限定の検査がない。画面からの起動条件とは別。 | [endpoints.rs L112](../../llmlb/src/api/router/endpoints.rs#L112-L138)、[endpoints.ts L284](../../llmlb/src/web/dashboard/src/lib/api/endpoints.ts#L284-L358)、[useEndpointPlaygroundViewModel.ts L138](../../llmlb/src/web/dashboard/src/viewmodels/useEndpointPlaygroundViewModel.ts#L138-L172) |
| FR-003 | #lb-playground または #lb-playground?model=… を開く。指定IDが候補にあれば初期選択に優先。初回に一致せず候補があれば先頭、候補が空なら未選択。ChatはAdminとViewerの両方にあり、ブラウザのJWTで `/api/dashboard/playground/chat/completions` へ送る。LBの画像生成は同じ接頭部の `images/generations` を使う。 | [App.tsx L14](../../llmlb/src/web/dashboard/src/App.tsx#L14-L32)、[LoadBalancerPlayground.tsx L34](../../llmlb/src/web/dashboard/src/pages/LoadBalancerPlayground.tsx#L34-L50)、[useLoadBalancerPlaygroundViewModel.ts L158](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L158-L168)、[useLoadBalancerPlaygroundViewModel.ts L221](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L221-L246)、[dashboard.rs L115](../../llmlb/src/api/router/dashboard.rs#L115-L139)、[ブラウザーの送信先](../../llmlb/src/web/dashboard/src/lib/api/chat.ts#L113-L133) |
| FR-004 | 両画面で会話消去、送信停止、画像・音声の添付、貼り付け、cURLのコピーと手動コピーの導線を提供。Enterで送信、Shift+Enterで改行、IME変換確定中は送信しない。 | [usePlayground.ts L16](../../llmlb/src/web/dashboard/src/hooks/usePlayground.ts#L16-L129)、[ChatForm.tsx L143](../../llmlb/src/web/dashboard/src/components/playground/ChatForm.tsx#L143-L183) |
| FR-005 | 初期設定はストリーミング有効、温度0.7、最大トークン16384。システム指示、温度、最大トークン、モデル最大コンテキストの利用、プリセット、リセットを扱う。 | [usePlayground.ts L24](../../llmlb/src/web/dashboard/src/hooks/usePlayground.ts#L24-L30)、[SettingsDialog.tsx L56](../../llmlb/src/web/dashboard/src/components/playground/SettingsDialog.tsx#L56-L171) |
| FR-006 | 画像生成専用モデルではテキストを必要とし非ストリームで画像を要求する。チャット兼用モデルはチャット扱い。URL・base64による複数画像を表示でき、生成画像は次の会話入力から除外する。 | [types.ts L13](../../llmlb/src/web/dashboard/src/components/playground/types.ts#L13-L31)、[types.ts L74](../../llmlb/src/web/dashboard/src/components/playground/types.ts#L74-L148)、[useLoadBalancerPlaygroundViewModel.ts L305](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L305-L355)、[useEndpointPlaygroundViewModel.ts L138](../../llmlb/src/web/dashboard/src/viewmodels/useEndpointPlaygroundViewModel.ts#L138-L172) |
| FR-007 | 送信失敗時は利用者の発言を残して入力文を戻す。利用者による停止を通常の送信エラーとして通知しない。会話は空で初期化し、再読込時に保存済み会話を読み戻す処理は確認できない。 | [usePlayground.ts L16](../../llmlb/src/web/dashboard/src/hooks/usePlayground.ts#L16-L31)、[useEndpointPlaygroundViewModel.ts L210](../../llmlb/src/web/dashboard/src/viewmodels/useEndpointPlaygroundViewModel.ts#L210-L266)、[useLoadBalancerPlaygroundViewModel.ts L415](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L415-L435) |
| FR-008 | LBのチャット完了後は要求履歴と実行を照合し、接続先別の件数・成功・失敗・平均時間を表示する。照合失敗でも会話の応答は残る。画像生成ではこの分布照合をしない。 | [useLoadBalancerPlaygroundViewModel.ts L77](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L77-L110)、[useLoadBalancerPlaygroundViewModel.ts L266](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L266-L304)、[useLoadBalancerPlaygroundViewModel.ts L340](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L340-L355)、[useLoadBalancerPlaygroundViewModel.ts L415](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L415-L435) |
| FR-009 | Load TestはLBのAdmin専用で、送信先は `/api/dashboard/playground/load-test/chat/completions`。初期値は200件・並列10・間隔0ミリ秒。モデルが必要で重複開始を防ぐ。空の入力には既定の試験文を使う。非ストリームで実行し、進捗・成功・失敗を表示。停止は新規発行を止め進行中のブラウザ要求も取り消す。 | [LoadBalancerPlayground.tsx L48](../../llmlb/src/web/dashboard/src/pages/LoadBalancerPlayground.tsx#L48-L130)、[useLoadBalancerPlaygroundViewModel.ts L26](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L26-L31)、[useLoadBalancerPlaygroundViewModel.ts L448](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L448-L553)、[dashboard.rs L141](../../llmlb/src/api/router/dashboard.rs#L141-L166) |
| FR-010 | 両画面のチャットは先頭候補の回答（content）と推論文（reasoning_contentを優先、なければreasoning）を分離する。推論文はShow reasoningで展開し、回答コピーには含めない。チャット用cURLではLBが送信用に変換する一方、直接指定は画面の会話列を使うため推論文・添付を含み得る。 | [応答の分離](../../llmlb/src/web/dashboard/src/lib/reasoning.ts#L38-L53)、[表示とコピー](../../llmlb/src/web/dashboard/src/components/playground/MessageList.tsx#L90-L119)、[送信用変換](../../llmlb/src/web/dashboard/src/components/playground/types.ts#L74-L99)、[LB](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L571-L582)、[直接指定](../../llmlb/src/web/dashboard/src/viewmodels/useEndpointPlaygroundViewModel.ts#L244-L278) |
| FR-011 | サーバーのTPS測定はJWTと変更必須の解除が必要。POST `/api/benchmarks/tps` はハンドラーでもAdminを要求。受付は202と実行IDを返す。GET `/api/benchmarks/tps/{run_id}` はAdminや起動者に限定されず、メモリ内に実行がなければ404。 | [経路](../../llmlb/src/api/router/dashboard.rs#L75-L80)、[一般JWT](../../llmlb/src/api/router/dashboard.rs#L187-L199)、[開始・照会](../../llmlb/src/api/benchmarks.rs#L249-L315)、[状態と上限](../../llmlb/src/api/benchmarks.rs#L25-L37) |
| FR-012 | TPS測定はモデル必須、既定20件・並列4（1〜500件・並列1〜64）。各試行はモデルを提供するOnlineの先を巡回し、固定文で非ストリームのChat、CompletionsまたはResponsesを直接要求する。送信から応答受領までを本文解析前に計時し、出力トークン数が正の成功標本でTPSを集計する。 | [入力](../../llmlb/src/api/benchmarks.rs#L81-L128)、[並列実行](../../llmlb/src/api/benchmarks.rs#L378-L400)、[選択・計測](../../llmlb/src/api/benchmarks.rs#L421-L489)、[本文と集計](../../llmlb/src/api/benchmarks.rs#L492-L594) |

## 受け入れ基準

現行の再現条件を示す。チェック欄は実行結果の記入用で、制約・欠陥を将来も維持する合意を意味しない。

- [ ] AC-001 （US-001、FR-001、FR-002）**Given** Onlineの接続先に複数のモデルがあり **When** 詳細から開いて先頭のモデルで送信する。 **Then** 指定した接続先用の経路を使い、LBで再配分しない。
- [ ] AC-002 （US-001、FR-004、FR-005）**Given** 初期状態で入力し **When** IME確定、Shift+Enter、送信のEnterを順に操作する。 **Then** 最後のEnterだけが送信を開始する。
- [ ] AC-003 （US-001、FR-007）**Given** チャット送信でエラーが起き **When** 送信処理が終了する。 **Then** 入力文が戻る。明示的な停止では通常の失敗通知が出ない。
- [ ] AC-004 （US-002、FR-003）**Given** 初回に存在しないモデル名を指定し **When** LBを候補ありで開く。 **Then** 候補の先頭が選ばれる。空の一覧で架空の選択を作らない。
- [ ] AC-005 （US-002、FR-004、FR-006、NFR-001）**Given** 画像専用モデルを選び **When** 文章で生成後にチャットへ切り替える。 **Then** 生成結果を表示し、次回送信時に生成画像を添付として再送しない。
- [ ] AC-006 （US-002、FR-007）**Given** 会話を送信した後に **When** ページを再読込する。 **Then** 会話列は空で始まり、サーバーの要求履歴も会話として自動挿入されない。
- [ ] AC-007 （US-002、FR-008、NFR-002）**Given** LBのチャット応答受信後に **When** 配分の履歴照合だけが失敗する。 **Then** 返答は残り、集計の失敗と送信失敗を区別できる。
- [ ] AC-008 （US-003、FR-003、FR-009）**Given** ViewerがLBを開き **When** 操作可能なモードを確認する。 **Then** Chatは利用でき、Load Testは管理者に限られる。
- [ ] AC-009 （US-003、FR-009、NFR-003）**Given** Adminがモデルを選択し **When** 試験を開始して途中で停止する。 **Then** 進捗を表示し、重ねて開始できず、停止後に新たな要求を発行しない。
- [ ] AC-010 （US-001、FR-004、NFR-001）**Given** チャット画面で **When** 4 MiBを超えるファイルを1件添付する。 **Then** 対象のファイルは添付上限を超え、通常の送信入力に加わらない。
- [ ] AC-011 （US-002、FR-010）**Given** LBで回答と推論文を別々に含む応答を受け **When** 推論文を展開して回答のコピー対象を確認する。 **Then** 推論文を読めるが回答コピーは本文だけ。チャット用cURLも推論文を含まない。
- [ ] AC-012 （US-003、FR-011）**Given** 変更必須を解消したViewerと、Adminが開始した既知の実行があり **When** Viewerの開始と結果参照の権限を比較する。 **Then** 開始は403。既存実行の参照にはAdmin条件がなく、保持中は取得できる。
- [ ] AC-013 （US-003、FR-011、FR-012）**Given** Adminがモデルだけを指定し、全試行で正常な応答を受けるが出力トークン数が未報告のとき **When** TPS測定を完了する。 **Then** 20件、並列上限4で実行し、成功20件に対しTPS標本は0件。

## 非機能要件

| ID | 観測できる制約・確認範囲 | 根拠 |
| --- | --- | --- |
| NFR-001 | チャット入力上限は画面で100,000文字、添付は1件4 MiB。ブラウザでの上限とHTTPリクエスト全体の上限は別。 | [types.ts L8](../../llmlb/src/web/dashboard/src/components/playground/types.ts#L8-L11)、[dashboard.rs L115](../../llmlb/src/api/router/dashboard.rs#L115-L139)、[usePlayground.ts L50](../../llmlb/src/web/dashboard/src/hooks/usePlayground.ts#L50-L67)、[useEndpointPlaygroundViewModel.ts L115](../../llmlb/src/web/dashboard/src/viewmodels/useEndpointPlaygroundViewModel.ts#L115-L125)、[useLoadBalancerPlaygroundViewModel.ts L307](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L307-L319) |
| NFR-002 | LBの分布照合は100件ずつ最大30ページ。該当履歴を取得できない場合もある。 | [useLoadBalancerPlaygroundViewModel.ts L266](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L266-L304) |
| NFR-003 | ブラウザーのLoad Testの試験件数と並列数は最小1、間隔は最小0ミリ秒に調整される。これは試験側の送信設定であり、組織に割り当てた実行枠ではない。 | [useLoadBalancerPlaygroundViewModel.ts L448](../../llmlb/src/web/dashboard/src/viewmodels/useLoadBalancerPlaygroundViewModel.ts#L448-L462) |

## 成功基準

- SC-001　同じモデルでも、接続先指定とLB経由、チャットと画像生成の4通りで使用する経路を判別できる。
- SC-002　LBの会話、配分集計、負荷試験で結果と失敗状態を独立に確認できる。

## エッジケースと既存仕様との差異

- [#945](https://github.com/akiojin/llmlb/issues/945) の同一利用者・同一オリジンでの現在の1会話の保存・復元は、基準版の共通会話状態とLB画面には見当たらない。Issue上の実施記録だけで基準版に搭載済みとは判定しない。
- [#1003](https://github.com/akiojin/llmlb/issues/1003) の画像生成導線は両画面にある。[#947](https://github.com/akiojin/llmlb/issues/947#issuecomment-6534004215) の受付時の組織・本人による帰属はなく、JWTによる画面内の実推論を公開APIキーの使用量とみなせない。

## 未決定

> **[統合後の判断](../README.md#observed-questions)**（下記の設問は第3版当時の原文）　Q-11の外部顧客分は端末への会話の永続保存を行わず、ログアウト・組織切替時に添付とシステム文も消去する（O-21）。Q-12の試験権限と使用枠は確認待ち。

- Q-11　[NEEDS CLARIFICATION: LBの会話をブラウザに保存するか。保存する場合、本文・添付の保持とログアウト時の消去をどう扱うか。]
- Q-12　[NEEDS CLARIFICATION: 直接指定・負荷試験・TPSベンチマークの起動と結果参照を誰に許し、内部の検証枠と顧客専有先の検証条件をどう定めるか。]

## 関連資料

[仕様索引](../README.md) ／ [SPEC-0287c2d1 推論プロキシの受付・転送・再試行](../SPEC-0287c2d1/spec.md) ／ [SPEC-93f145d3 エンドポイント選択・キュー・配分制御](../SPEC-93f145d3/spec.md) ／ [SPEC-30cb8020 認証・アカウント・APIキーと組織の扱い](../SPEC-30cb8020/spec.md) ／ [SPEC-6d1e2454 Dashboard の監視・管理画面](../SPEC-6d1e2454/spec.md)。両席の評価との対応は B-02、B-11、B-12、B-17／G-18、X-14。

<!-- artifact:spec END -->
