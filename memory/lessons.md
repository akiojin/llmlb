# Lessons Learned

ユーザーからの修正指示や作業中に学んだ教訓を記録し、再発を防止する。
セッション開始時にこのファイルを確認し、過去の教訓を踏まえて作業すること。

## 記録ルール

- 修正を受けたら、原因・正しい対応・再発防止ルールの3点を記録する
- 同じカテゴリの教訓はまとめて更新する
- 解消済み・陳腐化した教訓は削除する

## 教訓一覧

### tokio RwLock の write guard を .await をまたいで保持しない

- **事象**: `check_and_maybe_download` で `state.write().await` の write guard を名前付き変数として保持したまま `ensure_payload_ready().await` を呼び出し、内部で `state.read().await` を試みてデッドロック
- **原因**: tokio の `RwLock` はリエントラントではないため、同一タスクが write lock を保持したまま read lock を取得しようとすると永久にブロックされる。Rust の NLL はボローチェッカーの分析にのみ影響し、Drop のタイミング（スコープ末尾）は変えない
- **再発防止ルール**: `RwLockWriteGuard` / `RwLockReadGuard` は必ずスコープブロック `{ }` で囲み、`.await` をまたがせない。名前付きガード変数がある場合は `.await` の前に `drop()` するかブロックで囲む
- **次回チェック方法**: `state.write().await` を名前付き変数に束縛している箇所で、同一スコープ内に `.await` がないか grep で確認

### エンドポイントのヘルスチェック Online は推論成功を意味しない

- **事象**: Claude Code から `/v1/messages` に `openai/gpt-oss-20b` で問い合わせたところ、ダッシュボード上は Online 表示の LM Studio エンドポイントで 2 分ちょうど（= 120 s）で `502 OpenAI-compatible upstream request failed` が連発。成功率は 2.5% まで下がっていた
- **原因**: `/v1/models` への軽量ヘルスチェックは即応するが、20B モデルの初回 `/v1/chat/completions` は VRAM ロードだけで既定 `inference_timeout_secs=120` を超える。reqwest の `send()` がタイムアウトし `forward_to_endpoint` が Err を返す
- **再発防止ルール**: 502 系の症状を見たら、まずダッシュボードの Endpoints 成功率と Avg Response Time、該当 History の Duration / Error を確認する。ヘルスチェック通過だけでは推論可否を保証しないので、`inference_timeout_secs` をモデル規模に合わせて個別に設定する（目安: 20B 級は 600 s 以上、クラウドプロキシは 120 s でよい）
- **次回チェック方法**: Dashboard → Endpoints の該当行の成功率カラム、History → 該当レコードの Duration が `inference_timeout_secs` と一致していないかを確認する

### Anthropic 502 レスポンスの message はハードコードで、実エラーは握りつぶされる

- **事象**: クライアントには `OpenAI-compatible upstream request failed` としか返らず、タイムアウトなのか接続拒否なのか DNS なのか区別できない。原因特定が大幅に遅れた
- **原因**: `llmlb/src/api/anthropic.rs:500-504` で `forward_to_endpoint` の `Err` を固定文字列に差し替えている。`proxy.rs:394-401` の `tracing::error!` には reqwest の実エラーが出ているが、HTTP 応答には反映されない。`/v1/chat/completions` 側の同種パスも同じ構造
- **再発防止ルール**: 502 受領時はクライアント出力だけで判断せず、`Dashboard → History → Request Details → Error` フィールド、もしくは llmlb の標準エラー出力（tracing）を必ず確認する。中期的にはエラーメッセージの透過化（`LbError` の実メッセージを Anthropic 応答に流す）を別 SPEC で対応する
- **次回チェック方法**: `GET /api/request_history` または Dashboard の該当レコードの Error フィールド、llmlb プロセスの標準出力で `Failed to forward request to endpoint` の直近ログを確認

### マイグレーション番号は develop 最新と突き合わせてから確定する

- **事象**: PR #735 で `031_add_password_reset_tokens.sql` を追加したが、並行してマージされた #734 も `031_add_cloud_request_metrics.sql` を追加していた。CI（PR とマージした結果で実行）で `UNIQUE constraint failed: _sqlx_migrations.version` になり、DB を使う全テストが落ちた
- **原因**: ローカル検証を develop 取り込み前の HEAD で実行していたため、番号衝突を検出できなかった。並行 worktree が多い状況では migrations の採番が衝突しやすい
- **再発防止ルール**: 新規マイグレーションを追加・push する前に `git fetch origin develop` して `git ls-tree --name-only origin/develop llmlb/migrations/` の最大番号を確認し、衝突していれば繰り下げる。PR 作成前に origin/develop を取り込んだ状態で `cargo test` を実行する
- **次回チェック方法**: `git ls-tree --name-only origin/develop llmlb/migrations/ | tail -1` と自ブランチの新規マイグレーション番号を比較する

### 一時 git リポジトリを使うテストは git フックの環境変数を必ず解除する

- **事象**: `check-migration-versions.sh` の bats テストが pre-push フック（`make quality-checks`）内で実行された際、一時ディレクトリで行ったはずの `git init` / `git commit` / `git config user.*` が実リポジトリに作用し、作業ブランチに全ファイル削除コミットが積まれ、共有 git config に `[user] test` が追記された。その間に別 worktree の agent のコミット author が `test` になった
- **原因**: git フックは `GIT_DIR` などを export した状態で子プロセスを起動する。`GIT_DIR` が設定されていると、`cd` で別ディレクトリに移っても git は実リポジトリを操作する。直接 `bats` を実行したときは環境変数がないため再現しない
- **再発防止ルール**: 一時リポジトリを作る bats テストは必ず `tests/checks/helpers/git-sandbox.bash` の `git_sandbox_init` を経由する（`git rev-parse --local-env-vars` の unset、toplevel の assert、author は環境変数で指定し `git config` に書き込まない）。隔離そのものは `tests/checks/test-git-sandbox.bats` が囮リポジトリで回帰検証する
- **次回チェック方法**: テスト追加後は直接実行だけでなく `git push`（pre-push 経由）でも実行し、終了後に `git log -1`、`git status`、`git config --local --get user.email` が変化していないことを確認する

### localhost の MockServer は同一ホストの別プロセスからも要求を受ける

- **事象**: `test_health_check_falls_back_to_v1_models_when_api_health_fails_for_xllm` が、`--test-threads=1` の逐次実行にもかかわらず `GET /api/health` の呼び出し回数 2 で失敗した（Issue #748）。同じ時間帯に Playwright E2E の `llmlb serve` が並走していた
- **原因**: E2E のモックエンドポイントは `127.0.0.1:0` の一時ポートで xLLM として登録され、llmlb のヘルスチェッカーが 30 秒ごとに `GET /api/health` を送る。解放されたポートを wiremock の MockServer（同じく `127.0.0.1:0`）が再利用すると、別プロセスの要求がテストのモックに到達し、パスだけで照合する回数カウントに混入する
- **再発防止ルール**: 呼び出し回数を厳密に検証するテストでは、エンドポイントの `base_url` とモックのパスをテストごとに一意なベースパス（UUID）配下へ置き、外部からの要求を照合対象から外す。同時に、外部要求を注入しても結果が変わらないことをテストで保証する
- **追加の原因（同 Issue）**: `check_endpoint` は成功時に自動モデル同期を `tokio::spawn` し、`/v1/models` を叩く。高負荷時はこのバックグラウンド要求がアサーションより先に届き、`/v1/models` の回数が 1 増える
- **追加の再発防止ルール**: ヘルスチェック経路だけを数えるテストでは自動モデル同期を直近実行済みとしてスロットリングし、`check_endpoint` 後にバックグラウンド要求が届き切るのを待ってから回数を検証する
- **次回チェック方法**: `path("/api/health")` や `path("/v1/models")` を回数カウントや `.expect(n)` と組み合わせている箇所を grep し、ベースパスで隔離され、かつ spawn されるバックグラウンド要求を抑止しているか確認する

### Playwright E2E は起動前にポートの使用状況を確認する

- **事象**: `make e2e-playwright` が、常用中の別バージョンの `llmlb`（ポート 32768、`~/.llmlb` の実データ）に接続し、203 件失敗した。作成・削除の要求は 401 / 404 で拒否されデータは変わらなかったが、監査ログに試験の記録が残った
- **原因**: `playwright.config.ts` はローカル実行で `reuseExistingServer` が有効なため、32768 番で応答するサーバーがあれば、自前のサーバーを起動せずそれを使う
- **再発防止ルール**: E2E の前に `lsof -nP -iTCP:32768 -sTCP:LISTEN` を確認し、使用中なら `BASE_URL=http://127.0.0.1:<空きポート>` と隔離した `LLMLB_DATA_DIR` を指定して実行する
- **次回チェック方法**: 実行開始直後に、指定ポートで待ち受けているプロセスが自分の worktree の `target/debug/llmlb` であることを確認する

### OS 限定のコードから呼ぶ関数は、他の OS でも静的検査する

- **事象**: Windows で全検査に合格して push した変更が、CI の Linux だけ `function is never used` で失敗した（PR #1066）
- **原因**: 呼び出し元が Windows / macOS 限定の関数を、条件を付けずに定義した。試験からは呼んでいたが、試験以外のビルドでは未使用になる。手元の検査は、その OS の分しか見ない
- **再発防止ルール**: 呼び出し元が `#[cfg(target_os = ...)]` の中だけにある関数は、定義にも `#[cfg(target_os = ...)]` を付ける。すべての OS の試験から呼ぶ場合だけ `#[cfg(any(test, target_os = ...))]` にする
- **次回チェック方法**: `cfg(target_os` を含むファイルや、そこから呼ぶ関数を変えたら、push の前に WSL 等の Linux で `cargo clippy -p llmlb --all-targets -- -D warnings` を通す

### レビュー指摘は、件数を取得元と照合してから対応を終える

- **事象**: PR #1066 の1回目のレビューは13件だったが、10件だけを直して push し、画面側の3件を見落とした
- **原因**: 指摘を自分で書き写した一覧だけを見て対応し、取得元の件数と照合しなかった
- **再発防止ルール**: 対応表は `gh api --paginate repos/<owner>/<repo>/pulls/<番号>/comments` のコメントIDから作る。レビュー本文だけにある指摘（コード行に付かないもの）、返信に書かれた追加の指摘、PR の会話欄（`issues/<番号>/comments`）の修正依頼も加える
- **次回チェック方法**: push の前に、行コメントの指摘（返信は、新しい指摘を含むものだけ数える）、レビュー本文だけの指摘、会話欄の修正依頼の合計が、対応または理由を書いた件数と一致することを確認する

### 試験を足したら、push の前に flaky-patterns を先に回す

- **事象**: PR #1066 で、新しい試験に固定時間の待ち（`sleep`）を書き、push 前の検査で2回止まった
- **原因**: 同じファイルの既存の書き方を真似した。既存の分は許可の一覧に載っているが、増えた分は検査で止まる
- **再発防止ルール**: 試験で状態の変化を待つときは、`sleep` を挟んで繰り返さず、イベントバスの購読や `Notify` で待つ
- **次回チェック方法**: 試験を変えたら、コミットの前に `make flaky-patterns` を実行する

### RC 版の切替と確認を失敗経路まで検証する

- **原因**: ファイルの確認や削除の失敗を見逃し、切替後の設定と配布物に差が生じた。確認画面にはフォーカスを戻す Trigger がなかった。
- **対応**: 不在と読み取りエラーを区別し、削除を設定保存より先に行う。確認を開く前に呼び出し元を記録する。
- **次回の確認**: 削除失敗と削除後の保存失敗を別々に試す。Cancel と Escape で閉じ、元のボタンが消えた場合の復帰先も確かめる。

### 設定の保存失敗と並行する取得完了も試す

- **原因**: 配布物の削除後に設定の保存が失敗すると、取得開始時のチャンネルと版が一致したまま、実ファイルだけが消える。
- **対応**: 完了登録時に状態ロック内でファイルを確認する。起動時の設定読込失敗も未設定と区別する。
- **次回の確認**: 取得済みと取得中の両方で保存失敗を試し、DB が読めない場合に既定値を保存済みと扱わないことを確認する。

### モデルが「存在するか」は稼働中の提供先だけで判定しない

- **事象**: 画像入力の候補ゼロを理由別に返す修正（PR #1084）のあとも、同期だけで登録した唯一の提供先が停止すると `404 The model '<name>' does not exist` が返り、停止中である旨の 503 に届かなかった（Issue #1059 の独立レビューで差し戻し）
- **原因**: 候補ゼロの理由を作る処理より手前に、稼働中の提供先だけを見る存在確認（`find_by_model`）があった。回帰テストは別の稼働中の提供先や `models` テーブルへの登録を足した構成だけで、存在確認を通過する場合しか確かめていなかった
- **再発防止ルール**: 「知らない」と「今は使えない」を分ける判定では、停止中の提供先も含む検索（`find_by_model_any_status`）を使う。応答を理由別に分ける修正では、その分岐へ到達するまでの早期 return を先頭から読み、対象のモデルだけを登録した最小構成のテストを書く
- **次回チェック方法**: `rg -n "does not exist" llmlb/src/api` で 404 を返す箇所を洗い出し、直前の検索が稼働中だけを見ていないか確認する（`anthropic.rs` と `responses.rs` には同じ判定が残っている）

### 上流の申告は「対応」「非対応」「申告なし」の3つを区別する

- **事象**: LM Studio の一覧が `capabilities.vision: false` と明示しても、モデル詳細の取得に失敗すると前回の `image_input` が残り、画像つき要求が非対応のモデルへ届いた（Issue #1059 の独立レビューで差し戻し）
- **原因**: 一覧の申告を「対応あり」かどうかの真偽値だけで読み、明示的な `false` と申告なしを同じ扱いにした。そのうえで前回の能力を引き継ぐ判断を、詳細取得の成否だけに頼っていた
- **再発防止ルール**: 上流の真偽値を読むときは、`true`・`false`・キーなしを別々に扱う。前回の値を引き継ぐ処理を足すときは、どの入力が引き継ぎを打ち消すかを先に書き出し、その組み合わせ（明示的な否定 × 取得失敗）をテストにする
- **次回チェック方法**: 同期処理で `== Some(true)` や `!= Some(true)` と書いた箇所を見つけたら、`Some(false)` と `None` で結果が変わるべきかを確認する

### 検査対象を変える設定の変更は、機能修正と分けて扱う

- **事象**: gwt が worktree に生成した未追跡スキルの Markdown が `make markdownlint` で失敗したため、機能修正の PR #1084 に `.markdownlint-cli2.jsonc` の除外4件を混ぜ、独立レビューで無関係な変更として差し戻された。差し戻しに従って除外を外すと、今度は pre-push の `make quality-checks` が同じ生成物で止まり、push できなくなった（Issue #1059）。除外は develop に残し、生成物への恒久対応は別件とした
- **原因**: 手元の検査を通すことを優先し、リポジトリが追跡していないファイルの問題を、機能修正の PR の中で追跡対象の設定を変えて解決した。外す側でも、外した後に通常の検査が通るかを先に確かめなかった
- **再発防止ルール**: lint の除外や `.gitignore` など検査対象を変える変更は、機能修正の PR に混ぜず、別の Issue で扱う。生成物だけが原因で検査が失敗したら、通常の検査結果と、生成物のない書き出し（`git archive HEAD` の展開先）で同じ検査を実行した結果を分けて記録し、生成元へ報告する。未追跡の設定での抑止やフックの迂回はしない。既にある除外を外すときは、外した状態で `make quality-checks` が通ることを先に確認する
- **次回チェック方法**: PR の差分に `.markdownlint-cli2.jsonc` や `.gitignore` が含まれていたら、その PR の目的と関係があるか、変更後に `make markdownlint` が通るかを確認する

### 提供先を選ぶ条件と、送るモデル名を選ぶ条件を揃える

- **事象**: 画像つき要求の提供先は画像入力に対応する行があるかで選んでいたが、上流へ送るモデル名は能力を見ずに最初の一致行から選んでいた。同じ提供先に、同じ正規名を指す画像対応の行と非対応の行があると、画像つき要求が非対応のモデル名で送られた（Issue #1059、PR #1066 のレビューで判明）
- **原因**: 「どの提供先に送るか」と「どの名前で送るか」を別々の関数が決めており、能力の条件を前者にしか渡していなかった。テストは1つの提供先に1行だけの構成で、行が混在する場合を確かめていなかった
- **再発防止ルール**: 能力で候補を絞る処理を足すときは、その候補を使う後続の判断（モデル名の解決、ペイロードの書き換え）にも同じ条件を渡す。テストには、同じ提供先に条件を満たす行と満たさない行が混在する構成を含め、上流が受け取った `model` を検証する
- **次回チェック方法**: `resolve_runtime_model_name_for_endpoint` の呼び出し箇所で、提供先の選択に `SupportedAPI` を使っているのに名前の解決へ渡していないものがないか確認する

### トーストの文言は、通知領域の中で検証する

- **事象**: PR #1086 の Playwright が、dark の Load Test 拒否テストだけ 3 回続けて失敗した。`getByText(/Load Test sends text only/)` が 2 要素に一致し、strict mode 違反になった
- **原因**: Radix のトーストは、表示する本文とは別に、読み上げ用の `role="status"` 要素へ同じ文言を約 1 秒だけ複製する。正規表現や部分一致で画面全体を探すと、その 1 秒の間だけ両方に一致する。手元では判定が複製より先に終わり、合格していた。単体テストにも同じ書き方があり、判定を 200ms 遅らせると失敗した
- **再発防止ルール**: トーストの文言は通知領域（`getByRole('region', { name: /^Notifications/ })`）の中で探す。読み上げを検証するときは、短命な要素をポーリングで拾わず、`MutationObserver` で記録した内容を検証する
- **次回チェック方法**: トーストを検証するテストを足したら、`grep -n "getByText(/" <テストファイル>` で領域を限定していない正規表現が残っていないか確認し、E2E は `--repeat-each=5 --retries=0` で繰り返す
