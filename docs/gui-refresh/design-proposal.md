# llmlb 運用コンソール GUI 再設計案（統合版）

- 対象: `llmlb/src/web/dashboard/`（React 19 / Tailwind 4 / Radix / Recharts は維持）
- 成果物: 本書と静的モック `docs/gui-refresh/mock/index.html`（単一ファイル）
- 位置付け: 設計提案。実装は GitHub Issue（`gwt-spec`）で SPEC 化してから着手する
- 前提仕様: Issue #1011（キュー設定の実装）、#1005（仕様の正本、決定事項 Q1–Q17）、#947（組織管理）
- 経緯: Claude 案（`work/gui-refresh-claude`、`8c8c257c`）と Codex 案（`work/gui-refresh`）を相互レビューし、
  勝者を選ばず両案の強みを統合した。不足していた管理機能（組織・ユーザー・API キー・監査）は本版で補った

## 1. 目的と結論

llmlb のダッシュボードを「エンドポイントの監視画面」から、
**顧客テナント（組織）に推論を提供する事業者の運用コンソール**へ作り替える。目的は 4 つ。

1. 開いた瞬間に「いま正常か、何をすべきか」が分かる
2. TPS 優先ルーティングとキュー待機の挙動が画面から読み取れる
3. Issue #1011 のキュー設定を、誤設定しにくく監査可能な形で提供する
4. 組織（顧客）単位で、契約枠の消費・待機・利用量・メンバー・キーを一か所で管理できる

結論として、1 ページ 6 タブの構成をやめ、左サイドバーの画面単位ナビゲーション
（Operate / Tenants / Administer の 3 グループ）へ移行する。
表示する画面と操作は、ロール（全体管理者 / 組織管理者）ごとに出し分ける。

## 2. 相互レビュー

### 2.1 観点別の比較

| 観点 | Claude 案 | Codex 案 | 統合版の判断 |
|------|----------|---------|-------------|
| 情報設計 | 左サイドバー、判定行 → 指標 → 要対応 → ルーティング → キューの読み順。管理系は対象外としてナビに置かず | 上部 4 タブ、Dashboard を入口に旧 `?tab=` URL の移行先まで定義。管理系はアカウントメニューと Settings へ分散 | サイドバーを採用し、管理系を Tenants / Administer として第一級の画面にする。旧 URL の対応表は Codex 案を採用 |
| 画面ごとの判断のしやすさ | Needs attention を重大度順に並べ、各行に遷移先を 1 つ。Routing order で「なぜその先に流れるか」が見える | 指標に短い推移線、Request Rate の Now / 5 s avg / Peak。障害・混雑の調査手順を文章で定義。要対応の優先付けはない | 判定行・Needs attention・Routing order を軸にし、KPI の推移線とチャート要約（Now / 5 s avg / Peak）を Codex 案から加える |
| タイポグラフィ | IBM Plex Sans / Condensed / Mono を読み込み、列名は Condensed で 1 行に収める | Instrument Sans / Geist / JetBrains Mono 指定だがモックでは読み込まれず、システムフォントで表示 | IBM Plex 系を採用。実装ではバンドルし外部 CDN に依存しない |
| 色 | 状態色と系列色を分離し、系列色は dataviz 検証で明暗とも合格 | 暗い青灰色の面にティール 1 色。状態色の使い分けは文書で定義 | Claude 案のトークンを維持。組織識別色（記号）は Codex 案の発想を採用 |
| 余白・密度 | 1440 px で 6 KPI と 11 列表が収まる高密度 | 行が高く、設定の上書き行が縦に長い。固定の保存バーが内容に重なる | 高密度を基本にし、設定の上書きは表形式で 1 組織 1 行に収める |
| 状態表現 | Live / Paused / Updates delayed、空・該当なし・Pending・Caching、Online · errors | Loading・欠測（—）と実測 0 の区別、Retry、未保存・検証・保存中まで状態遷移で定義 | 両方を合わせ、§8 の状態表にまとめた。遅延時の Retry は Codex 案から採用 |
| #1011 の扱い | 空欄＝継承（プレースホルダーで既定値を表示）、保存時一括検証、フロー図、監査の即時追記 | 項目ごとの `Use global` チェックで明示上書きと継承を区別。Slot waiters を別列、15 分窓、理由別フォールバック、UTC 付き監査 `Global (120 s) → 60 s` | 継承 UI と指標定義は Codex 案、検証・フロー図・保存バー・実効値表示は Claude 案。詳細は §6.8 |
| 管理機能の置き場 | 対象外。ナビに置かない判断のみ | API Keys・パスワードはアカウント、利用者管理・承認・通知は Settings 配下。Playground の起動条件を定義 | どちらも画面がない。統合版で Organizations / Users / API Keys / Audit Log を新設し、Playground は起動条件付きで各画面から開く |
| 事業文脈 | 組織はキュー表の行としてのみ登場。顧客テナントの概念は弱い | 事業評価（顧客テナント・契約同時実行数・専用/共有プール）を別資料で整理したが、モックは組織 4 行の表まで | 組織を「顧客」として扱う。契約同時実行数（Running / limit）、専用/共有プール、月次利用量、未帰属利用を画面に出す |

### 2.2 それぞれの弱点（統合版で解消したもの）

- Claude 案: 組織が契約単位として見えない。管理機能の置き場が未定。指標の集計窓・母集団が未定義。
  空欄＝継承は「既定値と同じ値の明示上書き」を表せない。旧 URL の扱いがない。
- Codex 案: 要対応の優先付けとルーティング順の可視化がない。フォントが読み込まれない。
  エンドポイント追加・削除の操作がない。Success rate の接続先別が累計で、直近の劣化が見えない。
  設定行が縦に長く保存バーが重なる。

## 3. 統合で採ったもの

| 要素 | 採用元 | 統合版での形 |
|------|-------|-------------|
| 左サイドバーと画面単位のハッシュルート | Claude | Operate / Tenants / Administer の 3 グループ |
| 判定行（`1 critical issue and 3 warnings`） | Claude | アイコン + 文言、色だけに依存しない |
| Needs attention（重大度順、1 行 1 遷移先） | Claude | 組織の枠到達、未帰属キー、登録申請も対象に追加（新規） |
| Routing order（TPS 順位・使用スロット・対象外理由） | Claude | 専用プールの所属組織を記号で併記（新規） |
| KPI の短い推移線 | Codex | 6 KPI のうちライブ値の 4 個に付ける |
| Request rate の Now / 5 s avg / Peak と窓切替 | Codex | 窓は 1 min / 5 min（Codex 案は 30 s / 60 s） |
| Queued requests チャートと上限線 | Claude | 上限がデータから遠いときは線を出さない |
| Slot waiters を待機数と別列にする | Codex | Overview・組織 KPI・設定の説明すべてで区別 |
| 15 分窓の Avg wait / Fallbacks と理由別内訳 | Codex（窓）+ Claude（内訳表示） | `5 (5 timeout · 0 full)` |
| Running / 契約同時実行数のメーター | 新規（Codex の事業評価を画面化） | Overview の組織表、Organizations 一覧、組織管理者の KPI |
| エンドポイントの Runtime フィルタ、`Probe` 表記 | Codex | 現行の Latency を `Probe`（死活確認の応答時間）と明記 |
| 詳細ドロワー、追加・接続テスト・同期・削除 | Claude | ドロワーにプール（専用/共有）を追加 |
| 専用 / 共有プールの表示 | 新規（Codex の事業評価を画面化） | エンドポイント行の記号、ドロワー、組織詳細、追加ダイアログ |
| モデルの量子化バリアント、Availability フィルタ、Online / total | Codex | 行内の補足行・セレクト・ドット付き件数 |
| モデル行の展開（提供エンドポイント別） | Claude（展開）+ Codex（行内詳細の考え方） | 展開行にプールを追加 |
| 設定の `Use global` チェック | Codex | Claude 案の表レイアウト（1 組織 1 行、In effect 列）に入れる |
| 保存時一括検証、エラー一覧、フロー図、保存バー | Claude | フロー図は待機 0 で `Waiting disabled` |
| 監査の UTC 併記と `Global (120 s) → 60 s` 形式 | Codex | 設定画面の Recent changes と Audit Log の両方 |
| 監査ログのハッシュチェーン検証 | Codex（現行機能の維持方針） | Audit Log 画面の `Verify Chain` |
| 旧 URL の移行対応 | Codex | §4.3 |
| 現行コードの行番号付き移行表 | Codex | §10 に要約して統合 |
| 指標の定義（時点・母集団・注意点） | Codex | §7 |
| 状態と権限の表、保存処理の堅牢性 | Codex + Claude | §8 |
| 製品化のデータ契約 | Codex | §9 |
| Playground の起動条件 | Codex | §5.4 |
| 組織管理者向けの表示（自組織だけ） | Claude（設定・監査）+ Codex（閲覧専用 URL） | 画面単位で出し分け（§4.2） |
| Organizations / Users / API Keys / Audit Log 画面 | 新規 | §6.4–6.7 |
| IBM Plex 系と検証済みトークン | Claude | 変更なし |

## 4. 情報設計

### 4.1 グローバルナビゲーション

| グループ | 画面 | ルート | 内容 |
|---------|------|-------|------|
| Operate | Overview | `#overview` | 判定、主要指標、推移、ルーティング順、要対応、組織別キュー |
| Operate | Endpoints | `#endpoints?status=&runtime=&q=` | 一覧、詳細ドロワー、追加・テスト・同期・削除 |
| Operate | Models | `#models?q=&cap=&avail=` | 一覧、提供エンドポイントの展開 |
| Tenants | Organizations | `#orgs?archived=` | 顧客テナント、契約同時実行数、プール、月次利用量、作成・編集・アーカイブ |
| Tenants | Users | `#users?org=&q=` | 登録申請の承認、所属組織と組織ごとのロールの変更、未所属アカウント |
| Tenants | API Keys | `#keys?org=&inactive=` | 利用者（アカウント・組織）と発行者を分けた一覧、発行・失効 |
| Administer | Audit Log | `#audit?cat=&q=` | 全変更の履歴、変更前後、ハッシュチェーン検証 |
| Administer | Settings | `#settings/queue`、`#settings/updates` | キュー設定、更新 |

Requests、Usage（トークン統計・クライアント別）、System（ログ）、Notifications は
既存機能をそのまま移す画面で、本モックには置いていない（押しても遷移先がない項目を作らないため）。
Playground はナビ項目にせず、対象から開く画面としてモックに含める（§5.4）。
配置は Requests / Usage を Operate、System を Administer、Notifications を Settings の一節とする。

所属は複数所属とする（2026-12-13 オーナー決定、#947 にコメント。SPEC 骨子の TEN-002 FR-20〜FR-27）。
組織管理者・メンバーの画面は「選択中の組織コンテキスト」で表示し、2 つ以上の組織に所属するアカウントには、
サイドバー上部に組織の切替（`Organization` と現在の組織名、開くと所属組織とそれぞれのロール）を出す。
所属が 1 件でも、自分宛ての未処理の招待があれば切替を出し、そこで招待を受諾させる。所属 1 件で招待がなければ切替は出さない。
全体管理者は所属に依らず全組織を扱うため、切替は出さない。全体管理者に招待があるときは、全体管理者の画面を保ったまま「自分宛ての招待」の入口を出す（UI-001/FR-023・FR-025）。
切替は URL の `?org=` に保持する。所属していない組織や存在しない組織を指定した場合は、既定の組織へ黙って切り替えず、
どちらでも同じ「This organization isn't available」と自分の所属組織の選択肢だけを出す（存在の有無を示さない。SPEC 骨子 TEN-002/AC-32、相互レビュー R1-05）。
ブラウザーの「戻る」で別の組織の URL に戻る操作は、その組織の明示的な再選択として扱い、その時点の所属で再認可してから表示する。
組織コンテキストを持つ画面（Models の件数・検索・展開、要対応、Playground）は選択中の組織が使えるプールだけから作る（TEN-002/AC-31）。

### 4.2 ロール別の出し分け

| 画面 | 全体管理者 | 組織管理者（#947） | メンバー |
|------|-----------|------------------|---------|
| Overview | 全体 | 自組織だけの KPI・キュー・要対応 | 自分の利用状況（Usage で提供） |
| Endpoints | 編集可 | 表示しない | 表示しない |
| Models | 全体 | 閲覧のみ（エンドポイント詳細へは遷移しない） | 閲覧のみ |
| Organizations | 全組織、編集可 | `Organization`（単数）。所属組織の一覧（Your organizations: 組織ごとのロールと切替）と、選択中の組織だけの詳細。閲覧のみ | 表示しない |
| Users | 全員、編集可。所属組織と組織ごとのロールを一覧 | `Members` として選択中の組織のメンバーと、その組織でのロールだけ。他の所属は出さない。追加・招待・所属解除・ロール変更ができる（K-03） | 表示しない |
| API Keys | 全キー、発行・失効 | 自組織のキー、閲覧のみ | 自分のキー |
| Audit Log | 全件 | 表示しない（設定画面の履歴は自組織分のみ） | 表示しない |
| Settings | 編集可 | Request queue を読み取り専用、Updates は表示しない | 表示しない |
| Endpoint Playground | 利用可 | 導線を出さない（直接 URL は Overview へ戻す） | 導線を出さない |
| LB Playground | 利用可。組織を選んで実行、ルーティング候補まで表示 | 自組織に固定。要求 ID と待機ヘッダーを表示し、振り分け先の名前は出さない（UI-002/FR-023） | 未定義（モックにメンバーロールなし。§5.4） |

- 組織管理者・メンバーの列は、選択中の組織でのロールで決まる。同じアカウントでも組織を切り替えるとロールが変わりうる。
- 許可されない画面はナビに出さず、直接 URL を開いても Overview へ戻す。
- 権限がない操作は無効ボタンで見せず、出さない（例: 組織管理者に `Add Endpoint` を出さない）。
- 現行の `Viewer` ロールに全組織や全体設定の参照権限を自動付与しない（Codex 案の方針）。

### 4.3 画面遷移と URL

```text
Overview ─ View endpoint ─▶ エンドポイント詳細ドロワー（その場で開く）
   │     ─ View organization ─▶ 組織詳細ドロワー
   │     ─ Review limits ─▶ Settings › Request queue?org=<id>（該当行を強調）
   │     ─ View keys / Review requests / View model / Review update ─▶ 各画面
Organizations ─ 行 ─▶ 組織詳細 ─ Change ─▶ Settings › Request queue?org=<id>
                              ─ View all members / View keys ─▶ Users?org= / API Keys?org=
Endpoints ─ 行 ─▶ 詳細 ─ モデル名 ─▶ Models?q=（該当行を展開）
Models ─ 展開行のエンドポイント名 ─▶ 詳細ドロワー
       ─ Try（Ready かつ Chat 対応）─▶ LB Playground?model=<id>
Endpoints ─ 詳細 ─ Open Playground（Online のとき）─▶ Endpoint Playground（#playground/<id>）
共通ヘッダー ─ Playground ─▶ LB Playground
Endpoint Playground ─ Endpoint details ─▶ 詳細ドロワー
Settings › Recent changes ─ Open Audit Log ─▶ Audit Log?cat=Queue
```

- 検索・絞り込み・展開対象は URL に保持し、再読み込み・共有・戻る操作で復元する。
  入力途中の値、認証情報、リクエスト本文は URL に入れない。
- 詳細はモーダルではなく右ドロワーにし、一覧の並びとスクロール位置を保つ。
- Settings に未保存の変更がある状態で別画面へ移ると確認する（ブラウザ離脱は `beforeunload`）。
- 保存中（`Saving…`）は入力と `Discard` を止め、検証を通った値をそのまま保存・監査する。保存中の編集で範囲外の値が保存されることはない（UI-003/AC-01、R1-08）。

旧 URL の移行（Codex 案）:

| 旧 URL | 移行先 |
|-------|-------|
| `?tab=endpoints`、`?tab=models` | `#endpoints`、`#models` |
| タブ未指定 | `#overview` |
| `?tab=statistics`、`?tab=history`、`?tab=clients`、`?tab=logs` | Usage、Requests、Usage › Clients、System（`?tab=clients&ip=` の IP 条件は維持） |
| `#audit-log` | `#audit` |
| `#playground/<id>`、`#lb-playground?model=` | 変更しない |
| ログイン・登録・パスワード変更/再設定 | 独立したフローのまま |

## 5. 画面別の設計（運用）

### 5.1 Overview（全体管理者）

上から読む順に並べる。

1. 判定行: `1 critical issue and 3 warnings` / `Serving with 2 warnings` / `All systems serving normally`。
   隣に `6 of 8 endpoints online · 5 organizations · TPS-first routing`。
2. KPI 6 個: Active requests（使用 / 報告スロット）、Queued requests（待機 / 全体上限、補足に Slot waiters 数）、
   Request rate（5 秒平均）、Output speed（tok/s）、Success · 24 h、Endpoints online。
   ライブ値の 4 個には直近 60 秒の推移線を付ける。閾値超えのときだけ上辺に状態色の線を引き値の色を変える。
3. 左列: Request rate（1 min / 5 min、Now / 5 s avg / Peak）と Queued requests（上限線）の 2 チャート。
   単位が違うため 1 軸 2 チャートに分ける。その下に Routing order。
4. 右列: Needs attention。1280 px 未満では 1 列になり、Needs attention を先頭へ移す。
5. 全幅: Queue by organization。

Routing order: オンラインで TPS 計測済みのエンドポイントを TPS 降順に `#1..#n` で並べ、
TPS バーと使用スロットを表示する。画像・音声専用、オフライン、Pending は「Not ranked by TPS」に分け、
理由を 1 行で示す。専用プールのエンドポイントは所属組織の記号を併記する。

Needs attention の対象と重大度:

| 重大度 | 条件 | 遷移先 |
|-------|------|-------|
| critical | エンドポイントがオフライン、推論を拒否している未帰属の API キー | エンドポイント詳細 / API Keys |
| warning | 成功率 95% 未満、組織のキューが上限の 75% 以上、提供先がないモデル | 詳細 / Settings / Models |
| info | 組織が同時実行数の上限に達し Slot waiters がいる、登録申請、更新あり | 組織詳細 / Users / Settings › Updates |

Queue by organization（#1011 の可観測性要件を満たす表）:

| 列 | 内容 |
|----|------|
| Organization | 組織記号と名前。上書き設定があれば `Override` |
| Running / concurrency limit | 実行中 / 契約同時実行数。90% で危険色、75% で警告色 |
| Slot waiters | 組織の同時実行枠を待つ件数（待機上限の対象外、#1005 Q16） |
| Queued now / limit | エンドポイントの空きを待つ件数 / 実効上限（全体と組織の小さい方） |
| Avg wait · 15 min | §7 の定義 |
| Wait limit | 実効待機上限（0 は `Off`） |
| Fallbacks · 15 min | 回数と内訳（timeout / full） |

フッター行に全組織の合計（実行中 / 契約枠の合計、待機 / 全体上限）を出す。

### 5.2 Endpoints

- ツールバー: 検索（名前・URL）、状態セグメント（All / Online / Needs attention / Offline / Pending、件数付き）、
  Runtime セレクト、`Add Endpoint`。
- 列: Endpoint（名前・URL・専用プールの組織記号）、Runtime、Status、Output TPS、Active（実行中 / スロット）、
  Arrivals · 60 s（推移線）、Probe、Success · 24 h、Models、Last seen、行操作（Test connection / Sync models）。
- `Probe` はヘルスチェックの応答時間。推論の所要時間は Requests で見る（現行の Avg Response と Latency の重複を解消）。
- オンラインでも成功率 95% 未満なら `Online · errors`。状態値は API の online / pending / offline / error をそのまま使う。
- 詳細ドロワー: 状態・ルーティング順位・プール、直近エラー（推論タイムアウトが推奨値未満なら理由と推奨値）、
  指標 4 個、24 時間のヘルス帯、設定値、提供モデル、Delete / Sync Models / Test Connection。
- 追加ダイアログ: 名前（必須・重複不可）、Base URL（http/https）、Pool（共有 / 組織専用）、API キー（任意）。
  追加直後は Pending、初回ヘルスチェック後に Runtime 検出とモデル数を通知する。
- 削除は確認ダイアログで影響（ルーティング停止、実行中は完了、履歴は保持）を明記する。

### 5.3 Models

- ツールバー: 検索、Availability（Ready / Caching / Unavailable）、API チップ（件数付き）。
- 列: Model（ID と量子化バリアント）、Availability、APIs、Online / total（ドット付き）、Context、Avg TPS、Requests · 24 h。
- 行を展開すると提供エンドポイント別の状態・プール・TPS・Probe を表示する。
- 提供先が全てオフラインなら `Unavailable` とし、理由を行内に出す。
- 現行の Canonical / 全バリアント切替、列選択、追加ウィザード、ダウンロード、削除は機能を維持して配置する
  （追加・取得は「受理」と「利用可能」を区別、Codex 案）。本モックでは遷移先がないため置かない。

### 5.4 Playground の置き場

現行製品の Endpoint Playground と LoadBalancer Playground は再設計でも両方を残す（Codex 案の機能処遇）。
独立したナビ項目にはせず、対象から起動する。URL は現行と同じ `#playground/<id>` と `#lb-playground?model=` を保つ。

| 起動元 | 開く画面 | 表示条件 |
|-------|---------|---------|
| エンドポイント詳細ドロワーの `Open Playground` | Endpoint Playground | 全体管理者、かつエンドポイントが Online |
| Models の行の `Try` | LB Playground（そのモデルを選択済み） | 利用できるロール、Ready、Chat 対応、かつ実行者の組織のプールで提供されている |
| 共通ヘッダーの `Playground` | LB Playground | LB Playground を利用できるロール |
| 負荷試験・TPS ベンチマーク | LB 経由 | 全体管理者のみ。帰属先に選べるのは内部組織だけ。起動は管理操作として監査に残し、実推論を送る各子要求は帰属組織の同時実行枠・許可プール・待機・利用台帳を通す（SPEC 骨子 ALC-003/AC-05、O-18 の推奨案、相互レビュー R1-13）。モック対象外 |

**Endpoint Playground（接続先固定）**

- 画面上部の Target endpoint 帯に名前・URL・状態・Runtime・プールと `Fixed endpoint · no load balancing` を常に出し、
  送信先が固定されていることを画面だけで分かるようにする。送信先を変える操作は置かない。
- モデルの選択肢はそのエンドポイントが報告する Chat 対応モデルだけ。右列に実行中件数 / スロット、出力 TPS、直近の応答を出す。
- 実推論は Organization で選んだ内部組織に帰属する。選べるのは、送信者が所属し、そのエンドポイントを使える内部組織だけ（UI-002/FR-017）。その組織の同時実行枠を消費するかは AL-03 で未決定のため、画面には出さない（2026-12-14、UA-09）。
  顧客の専有エンドポイントは送信欄を出さず `Not available for testing` と専有先を出す（ALC-003/AC-06。顧客専有機の検証の承認経路は O-18 のインタビュー候補）。
- Online でないエンドポイントや存在しない ID を直接開いた場合は、送信欄を出さずに状態と Endpoints への導線を出す。

**LB Playground（ロードバランサー経由）**

- Target 帯に `Load balanced`、実行する組織、組織のプール（専有 / 共有）を出す。Online 台数は全体管理者にだけ出す（専有組織に自組織分の台数を出すかは営業の確認後に判断。相互レビュー第3ラウンド T-1）。
- 全体管理者は Organization で、自分が所属する内部組織を選んで実行する（UI-002/FR-017）。選んだ組織のプールの中で振り分ける。同時実行枠の消費は AL-03 で未決定のため、画面には出さない（2026-12-14、UA-09）。
  顧客組織を帰属先には選べない（顧客名義の代理実行を作らない。ALC-003/AC-06、O-18 の推奨案）。組織管理者は選択中の組織コンテキストに固定。
- 組織（コンテキスト・実行組織）を切り替えると、会話・システムプロンプト・候補・Recent requests を消す。切替前に送った要求の応答は前の組織に計上し、新しい画面には描画しない（TEN-002/AC-33）。
- 組織の待機設定が 0（待機無効）のときは、空きが無くても待機せず最も空いている先へ送り、`x-queue-status` を付けない（ALC-002/AC-021。ALC-002 版2で AC-014 は欠番になり、後継が AC-021）。
- 応答ごとに振り分け先（全体管理者は `via <endpoint>`、組織管理者は `request <要求 ID>`）、待機時間、所要時間、TTFT、出力トークン数、tok/s を出す。
- 右列の Routing に直近の振り分け先、即時 / 待機（待機ミリ秒）、`x-queue-status` と `x-queue-wait-ms` を出し、
  Recent requests にこのセッションの振り分け履歴を残す。
- 全体管理者だけに候補一覧（実行中 / スロット、TPS、スコア、選ばれた先）を出す。スコアは現行の TPS ÷ (実行中 + 1)。
  選択方式は SPEC 骨子の O-01 で未決定のため、方式が決まれば列を差し替える。
- 組織管理者には振り分け先の名前・URL・候補・スコアを出さず、問い合わせに使う要求 ID を出す（U-01 の推奨で双方一致。オーナー確認待ち）。
- 対応するエンドポイントが無い場合は、混雑とは区別した正規のエラー（503 `no_capable_nodes`）を応答欄に出す。

**共通**

- 送信は現行製品と同じく Enter、改行は Shift + Enter。IME の変換確定中の Enter では送信しない。生成中は Send が Stop に替わる。Max output tokens は 1〜32,768 を検証する。
- 画面の出し分けは補助で、実際の可否はサーバーの認可で決める（SPEC 骨子 UI-001 の範囲外）。
- メンバーロールの Playground 可否はモックに当該ロールが無いため未定義。SPEC-UI-001 で決める。

## 6. 画面別の設計（テナント管理・設定）

### 6.1 Overview（組織管理者）

自組織名を判定行の位置に置き、KPI を Running / Slot waiters / Queued now / Avg wait · 15 min /
Fallbacks · 15 min / Requests · this month の 6 個にする。他組織の存在を推測させる値（全体合計、他組織数）は出さない。
Needs attention は自組織に関係するもの（枠到達、キュー逼迫、利用中モデルの提供停止）だけにする。

### 6.2 事業文脈の扱い

組織は顧客テナントであり、運営会社自身も 1 組織（`Internal R&D`、`Internal` タグ）として並ぶ。
画面に出す事業上の量は次の 4 つに絞る。

1. 契約同時実行数（Concurrency limit）と現在の消費（Running）
2. プール（共有 / 専用）と専用エンドポイント
3. 月次の利用量（リクエスト数・トークン数、UTC の暦月）
4. 未帰属の利用（組織導入前のデータと未帰属キー。組織合計 + 未帰属 = 全体合計）

料金・請求は llmlb の責務外とし、画面に置かない。

### 6.3 Organizations

- 一覧: 組織、プール、Running / limit、Members、Keys、Requests · month、Tokens · month、Queue limits
  （`Global` / `Override` と実効値）。フッターに Unattributed 行。`Show archived` でアーカイブ済みも表示。
- 詳細ドロワー: 指標 4 個（Running、Queued now、Requests · month、Token coverage）、
  契約とルーティング（同時実行数、プール、キュー上限の出所と `Change` リンク、入出力トークン）、
  メンバー（最大 6 名と、その組織でのロール + `View all members`）、API キーへのリンク。
- 組織管理者には、一覧の上に `Your organizations`（所属組織、各組織での自分のロール、`Current` または `Switch to …`）を置く。
  下の一覧と詳細は選択中の組織だけを出す。
- 作成: 全体管理者だけ。名前（一意）、同時実行数（1–256）、**組織管理者（必須）**。組織管理者は既存アカウントから選ぶか、`Create a new account…` で名前とメールを入れてその場で作る。
  新しいアカウントには 1 回限りのパスワードを 1 度だけ表示し、初回サインインで変更させる（TEN-002/FR-028・AC-035、TEN-001/AC-015）。
- 編集: 名前と同時実行数。変更は監査に記録する。
- アーカイブ（K-04）: メンバーが残っていても実行できる。確認ダイアログに、終了する所属の数・失効するキーの数・取り消す招待の数・未所属になる人数と「履歴と監査は保持」を出す。
  確定すると全所属の終了・キーの失効・招待の取消を同時に行い、それぞれを監査に残す（TEN-002/FR-031・AC-041、UI-003/FR-030）。
  アーカイブ済みの組織は詳細の `Restore` で、組織管理者を1人指定して復元する。所属・キー・招待は戻らない。
  旧案の「先にメンバーを外す」は、最後の組織管理者を外せない決定（K-02）と両立しないため廃止した（監査 AU-01）。

### 6.4 Users

- 登録申請（Registration requests）を最上部に置き、`Approve` で組織とロールを選ばせる。`Reject` は確認付き。
- 未所属アカウントがあれば警告バナー（推論できない理由）と `Show Unassigned`。
- 一覧: アカウント（サービスアカウントは `Service`）、`Organizations and roles`（所属組織ごとに組織名とロール。
  全体管理者は `Global admin`、所属 0 件は `Unassigned`）、最終サインイン。組織の絞り込みは「その組織に所属するアカウント」。
  `Unassigned` の絞り込みと警告の件数は、所属 0 件の一般アカウントだけを数え、全体管理者を含めない（TEN-002/AC-29、相互レビュー R1-06）。
- 組織管理者の `Members` は、選択中の組織でのロールだけを `Role` 列に出し、メンバーが他に所属する組織は出さない。
  操作は次のとおり（K-03・K-05・K-06、TEN-002/AC-038〜AC-040・AC-044〜AC-046）。
  - `Add Member`: メールアドレスとロールを入れる。アカウントの有無にかかわらず 7 日有効の招待を送り、同じ結果を出す。所属は本人の受諾で成立する。
  - `Pending invitations`: 未処理の招待を一覧し、取り消せる。受諾待ちの人はメンバーの一覧と人数に入れない。
  - 招待された本人は、組織の切替メニュー（所属 0 件なら所属がない旨の画面）で招待を見て受諾する（UI-001/FR-020・FR-025）。全体管理者は「自分宛ての招待」の入口で受諾する（UI-001/FR-023）。新規の人は受諾画面で受諾する（UI-001/FR-024）。
  - 各行の `Role`（Member / Org admin）と `Remove`: 解除すると、その組織に帰属する本人のキーが失効する。
  - 唯一の組織管理者の行には `Only org admin` を出し、`Remove` を無効にする。ロールの変更も保存前に止める。
  - 自分を降格・解除したときは、その場で `Sign in again` を出す。
  - システムロール、他の組織、組織に属さない登録申請、キーの発行・失効の操作は出さない。
- 編集: 組織ごとに `Not a member` / `Member` / `Org admin` を選ぶ（所属の追加・解除・ロール変更）。Global admin は別項目。
  最後の全体管理者は降格できない（理由をヒントに表示、#947）。最後の組織管理者もその組織で降格・解除できない（`Only org admin of this organization.`、K-02）。所属を外すと、その組織に帰属するキーだけが失効し、
  過去の利用は記録時の組織に残る（説明文に明記）。再加入しても失効したキーは戻らない。変更は組織ごとに `Membership · <組織>` として監査に記録する。
  自分の `Global admin` を外して保存すると、その場で編集を止めて `Sign in again` を出す（TEN-001/AC-08、R1-07）。
- 承認: 最初の所属組織とロールを選ぶ。2 件目以降の所属は編集から追加する。

### 6.5 API Keys

- 一覧: キー名とプレフィックス、Used by（アカウントと組織）、Issued by、Created、Expires、Last used、Status。
  利用の帰属は「発行者」ではなく「利用アカウントとその組織」（#947）。
- 状態: Active / Expires soon（14 日以内）/ Unattributed · blocked（組織導入前のキー。組織の境界を有効にした後は推論を拒否する）/ Revoked / Expired。
- 発行: キー名、利用アカウントと帰属組織の組（`hsato · Kestrel Logistics` のように、アカウントが所属する組織だけを並べる）、有効期限（30 日・90 日・1 年。期限なしは選べない。TEN-001/AC-019）。
  使用量は選んだ組織に計上する（TEN-002 FR-24・FR-25）。発行後に 1 度だけ全文を表示し、コピーさせる。
- 失効: 確認ダイアログで影響（以後のリクエストは拒否）を明記する。

### 6.6 Audit Log

- カテゴリ（Queue / Organization / User / API key / Endpoint / Update）のチップと検索。
- 列: When（ローカル時刻と UTC）、Actor、Category、Target、Change（項目名と `from → to`）。
- 継承の開始・解除は `Global (120 s) → 300 s` / `300 s → Global (120 s)` の形で記録する。
- ハッシュチェーン検証（現行機能）を `Verify Chain` で実行し、結果と時刻を表示する。

### 6.7 Settings › Request queue（Issue #1011）

| 項目 | 仕様（#1005 確定値） | UI での扱い | 採用元 |
|------|-------------------|-----------|-------|
| Max wait | 既定 120 秒、0–600、0 は待機無効 | 秒単位の数値入力。0 で説明を即時表示、フロー図が `Waiting disabled` に変わる | Claude |
| Max queued | 既定 100、0–10000、0 はキュー無効 | 件数入力。全体 0 は全組織に作用すると明記 | Claude + Codex |
| 適用範囲 | 全体 + 組織上書き、モデル別なし | Global defaults と Organization overrides の 2 パネル | 共通 |
| 継承 | 未設定の組織は全体値を継承 | 組織 × 項目ごとの `Use global`。チェック中は継承値を読み取り専用で表示し、外すと表示値から編集開始。値が偶然同じでも明示上書きは区別 | Codex |
| 実効値 | 全体上限と組織上限の先に届いた方 | In effect 列に `Global` / `Override` と実効値（`300 s · ≤ 40 queued`）。組織値が全体を超えるときは `Capped by the global queue size` | Claude |
| 組織枠待ち | Max wait の対象外 | 上書きパネルのフッターと Overview の Slot waiters 列で説明 | Codex |
| 検証 | 範囲外は保存させない（クランプしない） | 入力中は検証しない。保存時に全項目を検証し、エラー一覧（リンク付き）+ インラインエラー + 最初のエラーへフォーカス。他の変更も含めて保存しない | Claude + Codex |
| 反映 | 次のリクエストから、再起動不要 | 保存バーに `apply to new requests as soon as you save`、保存後トースト | Claude |
| 権限 | 全体管理者のみ | 組織管理者は自組織の行だけを読み取り専用で表示し、鍵付きバナー。保存バーは出さない | Claude |
| 監査 | 誰が・いつ・何を・何から何へ | Recent changes に UTC 併記で表示、保存で先頭に追加。全体変更に追随しただけの組織は記録しない | Codex |

保存処理の堅牢性（Codex 案を採用）:

1. 取得中は編集させない（取得失敗時に既定値で上書きする事故を防ぐ）。
2. 送信中の二重操作を防ぎ、サーバーでも権限と範囲を検証する。400 応答もインラインエラーへ割り当てる。
3. 競合時は編集内容と最新値を比較させる。権限失効時は編集を止める。
4. 設定と監査記録の両方が確定してから成功を表示する。待機中の要求を新上限で切り捨てない。

### 6.8 Settings › Updates

更新バナーを常設せず、サイドバー下部の `vX.Y.Z available` と Needs attention の 1 行に集約する。
適用タイミング（When idle / At a scheduled time）と予約の取消を置く。
強制更新・ロールバック・ドレイン・更新履歴は現行機能を維持して同セクションへ移す。
適用中・失敗時は進捗と復旧導線を常時表示する（Codex 案）。

## 7. 指標の定義

Codex 案の定義を採用し、統合版で追加した指標を加えた。

| 表示 | 時点・母集団 | 注意点 |
|------|------------|-------|
| Running / concurrency limit | 現時点で実行中の組織の要求 / 契約同時実行数 | 新規。エンドポイントのスロットとは別物 |
| Slot waiters | 現時点で組織の同時実行枠を待つ件数 | 待機数・平均・フォールバックから分離 |
| Queued now / limit | 現時点でエンドポイントの空きを待つ件数 / 全体と組織上限の小さい方 | 分母は設定上の上限で残り枠の保証ではない。待機無効は `Off` |
| Avg wait · 15 min | 直近 15 分に待機を終えた要求の待機時間合計 ÷ 件数 | 時間切れを含め、即時選択・待機中・切断は除外。標本なしは `—` |
| Fallbacks · 15 min | 直近 15 分に時間切れ（timeout）か上限到達（full）で即時選択した回数 | 1 要求 1 回。設定 0 による無効化、通常の即時選択、対応先なしは除外 |
| Request rate | 秒別の到着数。Now、5 s avg、表示窓の Peak | 欠測を 0 で結ばない |
| Active requests | 実行中 / エンドポイントが報告したスロット合計 | スロットを報告しない先は件数のみ |
| Output speed | 全オンライン先の出力 tok/s 合計 | TPS 未計測の先は含めない |
| Success · 24 h | 直近 24 時間の成功数 ÷ 全要求数、件数で加重 | Codex 案の接続先別累計ではなく 24 時間窓にし、直近の劣化を見えるようにした |
| Requests / Tokens · month | UTC 暦月の組織別合計 | 組織合計 + 未帰属 = 全体。トークンは提供先の報告値で、カバー率を併記 |

## 8. 状態と権限の表現

| 状態 | 表現 | 例 |
|------|------|----|
| 初回取得 | 値の領域を確保し `Loading…`。取得済みの領域から操作可能 | — |
| ライブ | ヘッダーのピル。Live / Paused / Update delayed と時刻 | Pause で数値を止めて読める |
| 更新遅延 | 黄色ピル + バナー + ライブ値の減光 + `Retry` | 前回値と未取得を区別 |
| 正常 | 無彩色を基本、緑はバッジとドットのみ | `Online`、`Active` |
| 警告 | 琥珀 + 三角アイコン + 文言 | `Online · errors`、`Expires soon`、`Unassigned` |
| 危険 | 赤 + バツ印 + 文言 | `Offline`、`Unavailable` |
| 情報 | 青 + i アイコン | Slot waiters、更新あり、待機無効の説明 |
| 進行中 | スピナー + 文言 | `Pending`、`Caching`、`Saving…`、`Verifying…` |
| 欠測と 0 | 実測 0 は `0`、母数なし・未報告は `—` | TPS 未計測、平均待機の標本なし |
| 空 | 説明 + 次の行動 | `No endpoints registered yet` + `Add Endpoint` |
| 該当なし | 条件の再提示 + `Clear Filters` | 検索・絞り込み 0 件 |
| 未保存 | 保存バー（件数、Discard、Save Changes）、離脱確認 | Settings |
| 操作不可の理由 | 無効ボタン + 隣に理由 | `Archive`（メンバー残存）、最後の全体管理者 |

- 状態は色だけで伝えない（アイコンと文言を併記）。
- 自動更新で並び順や入力中の値を勝手に動かさない。読み上げは保存・エラー・接続変化に限る。

## 9. 製品化に向けたデータ設計と実装方針

### 9.1 現行で取得できる範囲（Codex 案の調査）

- `useDashboardDataViewModel.ts` は活動 1 秒・日計 5 秒、概要は WebSocket 接続時 10 秒・切断時 5 秒。
- `balancer/manager.rs` は全体の待機数のみで、エンドポイント別は固定 0。組織別集計は作れない。
- `api/proxy.rs` は通常の即時選択と上限超過、待機後の成功と時間切れが同じ戻り値にまとまる。
  フォールバック理由は選択判断の時点で記録する必要がある。

### 9.2 新たに合意するデータ

| 対象 | 必要な情報 |
|------|----------|
| 組織別の観測 | 組織 ID と名称、観測時刻、窓、Running、Slot waiters、Queued、待機時間合計と標本数、理由別フォールバック数 |
| 組織 | 同時実行数、プール（共有 / 専用と所属エンドポイント）、状態、月次利用量とトークンのカバー率 |
| キュー設定 | 全体値、組織別の明示値または継承、変更権限、設定の版、反映時刻 |
| 変更履歴 | 変更 ID、操作者、UTC、組織、項目ごとの旧値・新値と継承状態 |
| API キー | 利用アカウント・組織、発行者、期限、最終利用、未帰属フラグ |
| 短い推移線 | 単位、時間幅、同一間隔の観測値（履歴不足なら数値だけ） |

取得失敗時は 0 埋めや推計をせず、失敗を明示して前回時刻を残す。

### 9.3 React 側（vercel-react-best-practices）

- ルーティング: 現行の `parseHash` を画面単位に拡張。画面ごとに `React.lazy` で分割し、
  Recharts と Playground・追加ウィザードは使う画面だけが読み込む（`bundle-dynamic-imports`）。
- 取得: 権限確定後に概要・活動・キュー・組織を並列取得（`async-parallel`）。TanStack Query のキーに
  閲覧範囲と時間窓を含め、権限変更時に破棄する（`client-swr-dedup`）。
- 再描画: 1 秒更新は KPI・チャート・Routing order・組織表の葉コンポーネントだけが購読する
  （`rerender-defer-reads`、`rerender-memo`）。エンドポイント ID の索引で展開行を引く（`js-index-maps`）。
- フォーム: キュー設定は保存時検証。配信通知で編集中の下書きを上書きしない。
- 長い一覧: Requests・Audit Log・Users は件数が多い場合にページングまたは仮想化する。

## 10. 現行コードからの移行（要約）

Codex 案の行番号付き調査（基準 `2228c76e`）を、統合版の配置に合わせて要約した。

| 現行 | 移行先 |
|------|-------|
| `pages/Dashboard.tsx` の 6 タブと更新バナー | サイドバーの画面。更新の設定（認証要件・予約・履歴）は Settings › Updates |
| `Header.tsx` のボタン群とユーザーメニュー | Users / API Keys / Audit Log は Tenants・Administer、パスワード変更とサインアウトはサイドバー下部のアカウント |
| `OperationsOverview.tsx` の 12 タイルと健全性 1 行 | 判定行 + 6 KPI + Needs attention。日英混在を英語に統一 |
| `ActivityIndicator.tsx` | Request rate チャート（窓切替、一時停止、未取得・遅延の区別） |
| `EndpointTable.tsx`、`EndpointDetailModal.tsx` | Endpoints の表と右ドロワー。Avg Response と Latency の重複を解消し `Probe` に |
| `ModelsTable.tsx` と追加・取得・削除ダイアログ | Models。Ready を文字で、量子化・提供元・API を区別 |
| `TokenStatsSection.tsx` | Usage と Organizations の月次利用量 |
| `RequestHistoryTable.tsx`、`ClientRankingTable.tsx` | Requests と Usage › Clients。行クリックを名前付きリンクに |
| `LogViewer.tsx` | System（Administer）。通知だけを出す Clear は置かない |
| `AuditLog.tsx` | Audit Log。ハッシュチェーン検証を維持し、絶対時刻と変更前後を追加 |
| 背景グリッドとグロー（`bg-grid`、`glow-sm`） | 廃止。面と罫線のみ |

## 11. デザイン方針

### 11.1 トーン

「計器盤」。装飾より数値の可読性と状態の識別を優先する。背景グリッド・グロー・ガラス効果は廃止し、
面と罫線で構造を作る。動きはライブ値、状態ドット、ドロワーとダイアログの出入りに限り、
`prefers-reduced-motion` で止める。

### 11.2 タイポグラフィ

| 用途 | 書体 | 理由 |
|------|------|------|
| 本文・UI | IBM Plex Sans | 硬質で小さいサイズでも判読しやすい |
| 列名・ラベル（大文字） | IBM Plex Sans Condensed | 列の多い表でも列名を 1 行に収める |
| 数値・ID・URL | IBM Plex Mono（等幅数字） | ライブ更新で桁が揺れない |

実装時は `@fontsource` 等でバンドルし外部 CDN に依存しない（閉域網での利用を想定）。
Codex 案の Instrument Sans / Geist はモックで読み込まれず比較できなかったため、検証済みの Plex 系を残す。

### 11.3 色

ダークを既定、ライトを選択可能（現行の `useTheme` を維持）。トークンは現行の CSS 変数名
（`--background` / `--card` / `--primary` / `--destructive` / `--success` / `--warning` など）に対応付ける。

| 役割 | ダーク | ライト | 用途 |
|------|-------|-------|------|
| 背景 / パネル | `#0c0e11` / `#13161b` | `#f3f4f1` / `#ffffff` | 面 |
| アクセント | `#3fc8b0` | `#0d8a77` | 操作要素・現在地（現行ブランドのティールを継承） |
| チャート系列 1 / 2 | `#34b39d` / `#7b97ee` | `#0d8a77` / `#3459c9` | スループット / キュー。dataviz 検証で明暗とも全項目合格 |
| 正常 / 警告 / 危険 / 情報 | `#46c37b` / `#e8a93a` / `#f0604f` / `#8aa8ff` | `#1d8348` / `#9a6200` / `#c4352a` / `#3459c9` | 状態専用。系列色に流用しない |
| 組織記号 | 組織ごとの色を 16% の面に敷き、文字で識別 | 同左 | 色は補助。必ず 2 文字の記号と名前を併記 |

### 11.4 余白・コンポーネント・アクセシビリティ

- 4 px グリッド。パネル内 16 px、パネル間 16 px、ページ余白 28 px（狭い画面 16 px）。角丸はパネル 10 px、入力 6 px。
- 既存の `components/ui/`（Radix ベース）を使い、見た目をトークンで変える。右ドロワーは Radix Dialog の右寄せ版を追加する。
- スキップリンク、`aria-current`、表の `scope` と `aria-sort`、アイコンボタンの `aria-label`、`:focus-visible`、
  ネイティブ `<dialog>` のフォーカス管理、ラベル付き入力、`aria-live` の通知、`Intl` による日時・数値、
  `transition: all` 不使用、`color-scheme` と `theme-color` の追従（Web Interface Guidelines）。

## 12. 前提・依存と未決事項

- 組織（#947）は現行コードに未実装。組織関連の画面・列は #947 の組織モデルと #1011 の組織別集計 API を前提にする。
  組織機能より先に出す場合、Tenants グループと組織列は表示しない。
- 契約同時実行数・専用プールは事業評価（Codex 案の別資料）に基づく提案で、#947 / #1005 にはまだない。
  採用する場合は SPEC に追加してから実装する。
- 組織管理者に全体のエンドポイント状態を見せるか（基盤情報として）は #947 AC-8 の閲覧範囲で決める。
  統合版では見せない側に倒した。Models でも組織管理者にはエンドポイントの展開・稼働台数・TPS・24 時間件数を出さない（U-01、相互レビュー R1-03）。
- スロット数はエンドポイントが同時実行数を報告する場合だけ表示できる。
- 24 時間のヘルス帯は既存のヘルスチェック履歴（時刻・成否・応答時間・前後状態を保存し、30 日で削除）を観測時刻の 24 時間窓で集計して作る。
  未観測の区間は欠測として描き、要求の成功率とは区別する（U-02。第 1 ラウンドの「時系列が無ければ代替」は事実誤認だったため訂正）。
- フォールバック理由（timeout / full）は `proxy.rs` の選択時点で記録する変更が必要（§9.1）。
- トークンのカバー率（提供先が使用量を返した割合）は新たな集計が必要。

## 13. モックの見方

`docs/gui-refresh/mock/index.html` をブラウザで直接開く（ビルド不要）。画面内には製品に出る文言だけを置き、
状態の切り替えは URL で行う。フォントは Google Fonts から読み込む（モックのみ）。

| URL | 表示 |
|-----|------|
| `index.html` | 全体管理者。8 画面 |
| `index.html?role=org-admin` | 組織管理者（hsato。Northwind Health と Kestrel Logistics の 2 組織に所属し、既定は Northwind Health）。6 画面と LB Playground。Endpoint Playground の導線は出ない |
| `index.html?role=org-admin&org=kestrel` | 同じ hsato を Kestrel Logistics の組織コンテキストで開いた状態。所属していない組織を指定すると既定の組織で開く |
| `index.html?scenario=empty` | エンドポイント未登録の空状態 |
| `index.html?scenario=stale` | ライブ更新が遅延した状態（Retry で復帰） |
| `#settings/queue?org=harbor` | 該当組織の上書き行を強調 |
| `#endpoints?status=attention&runtime=vLLM`、`#keys?org=none` | URL に保持された絞り込み |

操作できるもの:

- 共通: テーマ切替、ライブ更新の一時停止と再開、遅延からの Retry、ドロワーと確認ダイアログ
- Overview: チャートの窓切替とホバー、要対応からの遷移
- Endpoints: 検索・状態・Runtime の絞り込み、並べ替え、追加（検証 → Pending → Online）、接続テスト、同期、削除
- Models: 検索・Availability・API の絞り込み、行の展開、Try から LB Playground へ
- Endpoint Playground（`#playground/ep1`）: モデル・システムプロンプト・温度・最大トークンの指定、送信と逐次表示、停止、消去。Offline の `#playground/ep7` は送信不可の状態表示
- LB Playground（`#lb-playground?model=qwen3-32b`）: 組織の切替、振り分け先と候補・待機ヘッダーの表示、セッション内の振り分け履歴
- Organizations: 作成・編集（検証付き）、アーカイブ（メンバー残存時は不可）、アーカイブ済みの表示
- Users: 登録申請の承認・却下、組織ごとの所属とロールの変更（解除した組織のキーだけ失効、最後の全体管理者の保護）
- 組織の切替（組織管理者）: サイドバー上部、または Organization 画面の `Switch to …` から
- API Keys: 発行（1 度だけの全文表示とコピー）、失効、組織・状態の絞り込み
- Audit Log: カテゴリと検索、ハッシュチェーン検証。上記すべての操作がここに記録される
- Settings: キュー設定の編集（`Use global`、範囲外エラー、保存、監査追記、未保存の離脱確認）、更新の予約と取消

数値は擬似データで 1 秒ごとに変動する。組織名・アカウント名は架空。
