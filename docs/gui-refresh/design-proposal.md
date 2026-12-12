# llmlb ダッシュボード GUI 再設計案

- 対象: `llmlb/src/web/dashboard/`（React 19 / Tailwind 4 / Radix / Recharts は維持）
- 成果物: 本書と静的モック `docs/gui-refresh/mock/index.html`
- 位置付け: 設計提案。実装は別途 SPEC 化（GitHub Issue の `gwt-spec`）してから着手する
- 前提仕様: Issue #1011（キュー設定の実装）、#1005（仕様の正本）、#947（組織管理）

## 1. 目的と結論

現行ダッシュボードは「機能はそろっているが、運用者が最初の 5 秒で状況を判断できない」状態にある。
再設計の目的は次の 3 つに絞る。

1. 開いた瞬間に「いま正常か、何をすべきか」が分かること
2. llmlb の本質であるルーティング（TPS 優先）とキュー待機の挙動が、画面から読み取れること
3. Issue #1011 のキュー設定を、誤設定しにくく監査可能な形で提供すること

結論として、タブ 1 枚に詰め込んだ構成をやめ、左サイドバーの画面単位ナビゲーションへ移行する。
Overview は「判定 → 指標 → 要対応 → ルーティング → キュー」の順で上から読める構成にする。

## 2. 現行の課題（コード通読の結果）

| # | 課題 | 根拠（現行コード） |
|---|------|------------------|
| 1 | 全機能が 1 ページのタブ（Endpoints / Models / Usage / Requests / Traffic / System）に詰め込まれ、URL で画面を共有できない | `pages/Dashboard.tsx` の `Tabs`。タブ状態はハッシュに出ない |
| 2 | 更新バナーが常時ページ最上部を占有し、設定ダイアログ（Auth / Schedule / History）もバナー内の歯車からしか開けない | `Dashboard.tsx` の `updateBanner` |
| 3 | 概要の指標が 6 + 6 タイルで同じ重みに並び、どれが異常か判断できない。表記に日本語（「処理中」「直近5秒平均」）と英語が混在 | `OperationsOverview.tsx` の `MetricCell` |
| 4 | 全体の健全性が「Healthy / Attention」の 1 行のみで、何が原因かは Action Items を読み解く必要がある | `OperationsOverview.tsx` の `operational-health` |
| 5 | TPS 優先ルーティングの順位が画面に出ない。運用者はなぜ特定ノードにだけ負荷が集中するかを推測するしかない | `EndpointTable.tsx` に TPS 列・順位なし |
| 6 | キュー待機は総数（Queued）のみ。組織別の待機数・平均待機時間・フォールバック回数は表示できない | `OperationsOverview.tsx`、#1011 の要件 11 が未対応 |
| 7 | エンドポイント詳細がモーダルで、一覧の文脈（並び順・フィルタ）を失う。11 列の表で列名に単位がない | `EndpointDetailModal.tsx`、`EndpointTable.tsx` |
| 8 | 主要操作（ユーザー管理・API キー・通知・監査ログ）がヘッダーのボタン群とユーザーメニューに分散 | `components/dashboard/Header.tsx` |
| 9 | 背景グリッドとグロー（`bg-grid`、`glow-sm`）が情報密度の高い画面でノイズになっている | `Dashboard.tsx`、`index.css` |

## 3. 情報設計

### 3.1 グローバルナビゲーション

左サイドバーに「Operate」「Administer」の 2 グループを置く。各画面はハッシュルートを持ち、URL で共有できる。

| グループ | 画面 | ルート | 内容 | 現行からの移設元 |
|---------|------|-------|------|----------------|
| Operate | Overview | `#overview` | 判定、主要指標、要対応、ルーティング順、キュー | `OperationsOverview` |
| Operate | Endpoints | `#endpoints` | 一覧・フィルタ・詳細ドロワー・追加 | Endpoints タブ |
| Operate | Models | `#models` | モデル一覧・提供エンドポイント | Models タブ |
| Operate | Requests | `#requests` | リクエスト履歴・詳細 | Requests タブ（本モック対象外） |
| Operate | Usage | `#usage` | トークン統計・クライアント別 | Usage / Traffic タブ（本モック対象外） |
| Administer | Settings | `#settings/<section>` | Request queue、Updates、Notifications | 更新バナー内の設定ダイアログ、通知モーダル |
| Administer | Users / API Keys / Audit log | `#users` ほか | 管理系 | ヘッダーのボタン・ユーザーメニュー（本モック対象外） |
| — | Playground | `#lb-playground` | 既存のまま | ヘッダーボタン（本モック対象外） |

本モックは指定の 4 画面（Overview / Endpoints / Models / Settings）だけをナビに載せている。
押しても遷移先がない項目は「押せるのに効かない」要素になるため、対象外の画面はモックに置かない。

### 3.2 画面遷移

```text
Overview ──「View endpoint」──▶ Endpoints（詳細ドロワーを開いた状態）
   │      ──「View model」────▶ Models（?q= で該当モデルに絞込み・展開）
   │      ──「Review limits」─▶ Settings › Request queue
   │      ──「Review update」─▶ Settings › Updates
   │      ──Routing order の名前─▶ 詳細ドロワー（Overview 上で開く）
Endpoints ──行の名前──▶ 詳細ドロワー ──モデル名──▶ Models（?q=）
Models ──展開行のエンドポイント名──▶ 詳細ドロワー
Sidebar の「vX.Y.Z available」──▶ Settings › Updates
```

- 一覧のフィルタ・検索は URL クエリに保持する（`#endpoints?status=attention&q=l40s`、`#models?cap=Embeddings`）。
  リロード・共有しても同じ表示になる。
- 詳細はモーダルではなく右ドロワーにする。一覧の並び・スクロール位置を保ったまま比較できる。
- Settings で未保存の変更がある状態で別画面へ移ると確認ダイアログを出す（ブラウザ離脱は `beforeunload`）。

### 3.3 Overview の構成（上から読む順）

1. 判定行: `1 critical issue and 2 warnings` / `Serving with 2 warnings` / `All systems serving normally`。
   アイコン + 文言で示し、色だけに依存しない。
2. 主要指標 6 個: Active requests（使用スロット / 総スロット）、Waiting in queue（平均待機・上限）、
   Requests/s（5 秒平均）、Output TPS、Success 24 h、Endpoints online。
   閾値を超えた指標だけ上辺に状態色の線を引き、値の色を変える。平常時は無彩色。
3. 左列: Requests per second と Queue depth の 2 チャート（単位が異なるため 1 軸 2 チャートに分ける）、
   その下に Queue by organization。
4. 右列: Needs attention（重大度順、各行に遷移先ボタン）、Routing order（TPS 降順の順位・使用スロット）。
5. 狭い画面（1280px 未満）では 1 列になり、Needs attention を先頭へ移す。

## 4. 画面別の設計

### 4.1 Overview

- Routing order: llmlb の TPS 優先ルーティングを可視化する本案の中心要素。
  オンラインで TPS を計測済みのエンドポイントを TPS 降順に `#1..#n` で並べ、TPS バーと使用スロットを表示する。
  TPS 未計測・オフライン・Pending は「Not ranked by TPS」に分けて表示し、なぜ振り分け対象外かを 1 行で示す。
- Needs attention: 既存 `action_items` を拡張し、オフライン、成功率低下、キュー上限接近（組織別上限の 75% 以上）、
  提供エンドポイントがないモデル、更新の有無を重大度順に並べる。各行に遷移先を 1 つだけ置く。
- Queue by organization: #1011 の可観測性要件（組織別の待機数・平均待機時間・フォールバック回数）を満たす表。

  | 列 | 内容 |
  |----|------|
  | Organization | 組織名。上書き設定がある組織には `Override` タグ。組織の同時接続数上限で保留中の件数を補足行に表示 |
  | Waiting / limit | 現在の待機数と、その組織に効いている上限（メーター付き。75% で警告色、90% で危険色） |
  | Avg wait | 平均待機時間 |
  | Wait limit | その組織に効いている待機上限（0 は `off`） |
  | Fallbacks · 24 h | フォールバック回数。内訳（timeout / over limit）を併記 |

  フッター行に全体（全体上限に対する合計）を出す。組織枠待ちは待機上限の対象外（#1005 Q16）のため、
  「held at organization concurrency limit」として待機数と区別して表示する。

### 4.2 Endpoints

- ツールバー: 検索（名前・URL）、状態セグメント（All / Online / Needs attention / Offline / Pending、件数付き）、`Add Endpoint`。
  現行の Type フィルタ（14 種）は使用頻度が低いため初期表示から外し、検索で代替する。
- 表の列: Endpoint（名前 + URL + 種別）、Status、Output TPS、In flight、Req/s · 60 s、Latency、Success · 24 h、Models、
  Last seen、行操作（Test connection / Sync models）。単位は列名か値に必ず付ける。
  24 時間のリクエスト数は詳細ドロワーに置き、表の幅を 1440px 幅の画面に収める。
- 状態表示は API の状態値（online / pending / offline / error）をそのまま使い、新しい状態を作らない。
  オンラインでも成功率が 95% 未満なら `Online · errors` の警告バッジを出す（action item と同じ判定）。
- 詳細ドロワー: 状態・ルーティング順位、直近エラー（推論タイムアウトが推奨値未満なら理由と推奨値を併記）、
  指標 4 個、24 時間のヘルス帯、設定値、提供モデル（Models 画面へのリンク）、操作（Delete / Sync Models / Test Connection）。
- 削除は確認ダイアログを必須とし、影響（ルーティング停止、実行中は完了、履歴は保持）を明記する。
- 追加ダイアログはインライン検証（必須、重複名、http/https の URL）で、最初のエラー項目にフォーカスを移す。
  追加直後は `Pending` で表示し、初回ヘルスチェック後に種別検出・モデル同期の結果を通知する。

### 4.3 Models

- ツールバー: 検索（モデル ID）、機能チップ（Chat / Responses / Completion / Embeddings / Image input / Image generation / Speech to text、件数付き）。
- 表の列: Model、Status（Ready / Caching / Pending / Unavailable）、Capabilities、Serving endpoints（オンライン数 / 総数 + ドット）、
  Context、Avg TPS、Requests · 24 h。
- 行を展開すると提供エンドポイントごとの状態・TPS・レイテンシを表示する。
- 提供エンドポイントが全てオフラインのモデルは `Unavailable` とし、理由を行内に出す。
- 現行の Canonical / Detail 切替、モデル追加ウィザード、ダウンロード、Playground 起動は機能を維持し、実装時にツールバー右端と行操作へ配置する
  （本モックでは遷移先がないため置かない）。

### 4.4 Settings › Request queue（Issue #1011）

| 項目 | 仕様（#1005 確定値） | UI での扱い |
|------|-------------------|-----------|
| Max wait | 既定 120 秒、0–600、0 は待機無効 | 秒単位の数値入力。0 を入れると「待機無効」の説明を即時表示 |
| Max waiting requests | 既定 100、0–10000、0 はキュー無効 | 件数の数値入力。0 の説明も同様 |
| 適用範囲 | 全体 + 組織別上書き、モデル別なし | Global defaults と Organization overrides の 2 パネル |
| 継承 | 未設定の組織は全体値を継承 | 上書き欄を空にすると継承。プレースホルダーに `120 default` と継承値を表示し、Applies 列に `Default` / `Override` と実効値 |
| 二重制限 | 全体上限と組織別上限の先に届いた方 | 上書きパネルの説明に「Each organization is also capped by the global limit」と明記 |
| バリデーション | 範囲外は保存させない（クランプしない） | 入力中は検証しない。保存時にまとめて検証し、エラー一覧（各項目へのリンク付き）+ 項目ごとのインラインエラー + 最初のエラーへフォーカス |
| 反映 | 即時（次のリクエストから） | 保存バーに「applies to new requests immediately after saving」、保存後トーストで再提示 |
| 権限 | 全体管理者のみ変更可 | それ以外は入力を読み取り専用（破線枠）にし、鍵アイコン付きの説明を出す。保存バーは出さない |
| 監査 | 誰が・いつ・何を何から何へ | Recent changes に監査ログの該当記録を表示。保存すると即座に先頭へ追加 |

- 保存バーは変更がある時だけ画面下部に固定表示し、変更件数・Discard・Save Changes を置く。
- 冒頭のフロー図（All endpoints busy → Wait up to N s → 空き次第 TPS 順 / 上限到達で最も空いている先）で、
  「混雑でエラーにしない」不変条件を運用者に伝える。入力中の待機上限値がフロー図に即時反映される。
- 組織管理者（#947）には自組織の行と、全体・自組織に関する変更履歴だけを表示する。他組織の存在を推測させない。

### 4.5 Settings › Updates

- 更新バナーを常設せず、サイドバー下部の `vX.Y.Z available` と Needs attention の 1 行に集約する。
- 適用タイミング（When idle / At a scheduled time）と予約の取消を Settings に置く。
  強制更新・ロールバック・更新履歴は現行機能を維持して同セクションへ移す（本モックでは省略）。

## 5. 状態表示の設計

| 状態 | 表現 | 例 |
|------|------|----|
| 正常 | 無彩色を基本とし、緑はバッジとドットのみ | `Online` |
| 警告 | 琥珀色 + 三角アイコン + 文言 | `Online · errors`、キュー 75% 以上 |
| 危険 | 赤 + バツ印アイコン + 文言 | `Offline`、Success 24 h が 95% 未満 |
| 情報 | 青 + i アイコン | 更新あり、待機無効の説明 |
| 進行中 | スピナー + 文言 | `Pending`、`Caching`、`Saving…`、`Adding…` |
| 未計測 | `–`（0 と区別） | TPS 未計測、レイテンシ未取得 |
| 空 | 説明 + 次の行動ボタン | `No endpoints registered yet` + `Add Endpoint` |
| 該当なし | 条件の再提示 + 解除ボタン | `No endpoints match` + `Clear filters` |
| ライブ更新 | ヘッダーのピル。Live / Paused / Updates delayed | 一時停止ボタンで数値の動きを止めて読める |
| 更新遅延 | 黄色ピル + ページ上部バナー + ライブ値の減光 | 最終更新時刻を明示 |

- 状態は色だけで伝えない（アイコンと文言を必ず併記）。
- ボタンの無効化は、状態と連動する場合だけ使う（例: オフラインのエンドポイントは `Sync Models` 不可、上書きがない組織は `Use defaults` 不可）。
- 権限がない操作は無効ボタンで見せず、表示しない（例: 組織管理者には `Add Endpoint` を出さない）。

## 6. デザイン方針

### 6.1 トーン

「計器盤」。装飾よりも数値の可読性と状態の識別を優先する。背景グリッド・グロー・ガラス効果は廃止し、
面（パネル）と罫線だけで構造を作る。動きはライブ値の更新、状態ドットの脈動、ドロワーとダイアログの出入りに限定し、
`prefers-reduced-motion` で止める。

### 6.2 タイポグラフィ

| 用途 | 書体 | 理由 |
|------|------|------|
| 本文・UI | IBM Plex Sans | インフラ系 UI に馴染む硬質さと、小さいサイズでの判読性 |
| 見出しラベル・列名（大文字） | IBM Plex Sans Condensed | 列数の多い表でも列名を 1 行に収める |
| 数値・ID・URL | IBM Plex Mono（等幅数字） | 桁がそろい、ライブ更新で数字が揺れない |

- 実装時はフォントを `@fontsource` 等でバンドルし、外部 CDN に依存しない（llmlb は閉域網で使われるため）。
- 現行の Geist / Instrument Sans / JetBrains Mono と Google Fonts の `@import` は置き換える。

### 6.3 色

ダークを既定、ライトを選択可能とする（現行の `useTheme` を維持）。トークンは現行の CSS 変数名
（`--background` / `--card` / `--primary` / `--destructive` / `--success` / `--warning` など）に対応付けて置き換える。

| 役割 | ダーク | ライト | 用途 |
|------|-------|-------|------|
| 背景 / パネル | `#0c0e11` / `#13161b` | `#f3f4f1` / `#ffffff` | 面 |
| アクセント | `#3fc8b0` | `#0d8a77` | 操作要素・現在地（現行ブランドのティールを継承） |
| チャート系列 1 / 2 | `#34b39d` / `#7b97ee` | `#0d8a77` / `#3459c9` | スループット / キュー。dataviz 検証スクリプトで明暗とも全項目合格 |
| 正常 / 警告 / 危険 / 情報 | `#46c37b` / `#e8a93a` / `#f0604f` / `#8aa8ff` | `#1d8348` / `#9a6200` / `#c4352a` / `#3459c9` | 状態専用。系列色には流用しない |

### 6.4 余白とコンポーネント

- 4px グリッド。パネル内余白 16px、パネル間 16px、ページ余白 28px（狭い画面 16px）。
- 角丸はパネル 10px、入力・ボタン 6px、バッジは丸。
- コンポーネントは既存の `components/ui/`（Radix ベース）を使い、見た目だけをトークンで変える。
  ドロワーは Radix Dialog の右寄せ版を追加する。

### 6.5 アクセシビリティとガイドライン準拠

Web Interface Guidelines（`web-design-guidelines` スキル）の主要項目をモックで満たしている。

- スキップリンク、`aria-current`、表の `scope` と `aria-sort`、アイコンだけのボタンへの `aria-label`
- `:focus-visible` のフォーカスリング、ネイティブ `<dialog>` によるフォーカス管理と Esc
- フォームの `label`、`inputmode`、`autocomplete="off"`、保存時の最初のエラーへのフォーカス、`aria-live` の通知
- 日時・数値は `Intl.DateTimeFormat` / `Intl.NumberFormat`、数値列は等幅数字
- `transition: all` を使わない、`prefers-reduced-motion` に対応、`color-scheme` と `theme-color` をテーマに追従

## 7. 実装方針（React 側）

`vercel-react-best-practices` のうち、本 SPA に関係する項目を実装時の前提にする。

- ルーティング: 現行の `parseHash` を画面単位に拡張し、フィルタはハッシュのクエリへ同期する。
  画面ごとに `React.lazy` で分割し、Recharts を使う画面だけが読み込む（`bundle-dynamic-imports`）。
- データ取得: 既存のビューモデル（`viewmodels/`）単位を維持し、画面に必要な取得だけを並列に行う（`async-parallel`）。
  ライブ値（1 秒更新）は指標・チャート・Routing order の葉コンポーネントだけが購読し、表全体を再描画しない
  （`rerender-defer-reads`、`rerender-memo`）。
- 一時停止: ライブ購読を止めるだけで、取得は継続する（再開時に最新値へ追いつく）。
- 長い一覧: Requests は 50 件超で仮想化する（`rendering-content-visibility`）。
- キュー設定フォーム: 入力は非制御 + 保存時検証とし、キー入力ごとの再描画を避ける。
  保存 API の 400 応答（範囲外）もインラインエラーへ割り当てる（クライアント検証はサーバー検証の代わりにしない）。

## 8. 現行との差分

| 項目 | 現行 | 再設計 |
|------|------|-------|
| ナビゲーション | 1 ページ + 6 タブ、ヘッダーにボタン群 | 左サイドバー、画面単位のハッシュルート |
| 概要 | 12 タイルが同列、健全性 1 行 | 判定行 + 6 指標 + 要対応 + ルーティング順 |
| ルーティングの見える化 | なし | Routing order（TPS 順位・使用スロット・対象外理由） |
| キュー | 総待機数のみ | 組織別の待機数・平均待機・フォールバック内訳、待機数チャートと上限線 |
| キュー設定 | なし（コード定数） | Settings › Request queue（全体 + 組織上書き、保存時検証、監査表示） |
| エンドポイント詳細 | モーダル | 右ドロワー（一覧の文脈を維持） |
| 更新通知 | 常設バナー + バナー内の設定 | サイドバーの小さな通知 + Settings › Updates |
| 表示言語 | 日英混在 | 英語に統一 |
| 装飾 | 背景グリッド・グロー・ガラス | 面と罫線のみ |
| フォント | Google Fonts を CSS から読み込み | バンドルした IBM Plex 系 |

## 9. 前提・依存と未決事項

- 組織（#947）は現行コードに未実装。Queue by organization と組織上書きは #947 の組織モデルと、
  #1011 の組織別集計 API を前提にする。組織機能より先に出す場合は、組織関連の行・列を表示しない。
- 組織管理者に Overview のどこまでを見せるか（エンドポイント状態・全体スループットは基盤情報として見せるか）は、
  #947 AC-8 の閲覧範囲に合わせて決める必要がある。モックでは キュー関連だけを自組織に絞っている。
- 「スロット数」（In flight の分母）はエンドポイントが同時実行数を報告する場合のみ表示できる。
  報告しないエンドポイントは件数だけを表示する。
- エンドポイント別の 24 時間ヘルス帯にはヘルスチェック結果の時系列が必要になる。現行 API で取得できるかは実装 SPEC で確認し、
  取得できない場合は日次統計（`EndpointDailyStatEntry`）の成功率で代替する。
- フォールバック回数の内訳（timeout / over limit）は #1011 の集計で区別して記録することを前提にする。

## 10. モックの見方

`docs/gui-refresh/mock/index.html` をブラウザで直接開く（ビルド不要、単一ファイル）。
画面内には実製品に出る文言だけを置き、状態の切り替えは URL で行う。

| URL | 表示 |
|-----|------|
| `index.html#overview` / `#endpoints` / `#models` / `#settings` | 4 画面（全体管理者） |
| `index.html?role=org-admin#settings` | 組織管理者の閲覧専用表示 |
| `index.html?scenario=empty` | エンドポイント未登録の空状態 |
| `index.html?scenario=stale` | ライブ更新が遅延している状態 |
| `#endpoints?status=attention`、`#models?cap=Embeddings` | URL に保持されたフィルタ |

モックで操作できるもの: テーマ切替、ライブ更新の一時停止、エンドポイントの追加・接続テスト・モデル同期・削除、
並べ替え・検索・フィルタ、モデル行の展開、キュー設定の編集・保存（範囲外エラー、監査記録の追加、未保存の離脱確認）、
更新の予約と取消。数値は擬似データで、1 秒ごとに変動する。
