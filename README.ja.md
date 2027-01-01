# LLM Load Balancer

[English](./README.md) | 日本語

## 概要

LLM Load Balancer は、複数マシンに配置した推論ランタイムを統合し、単一の OpenAI 互換 API（`/v1/*`）を提供する Rust 製ロードバランサーです。テキスト生成だけでなく、音声認識・音声合成・画像生成などマルチモーダルな AI 機能を統一されたインターフェースで提供します。

### ビジョン

LLM Load Balancer は以下の3つの主要なユースケースに対応します：

1. **プライベート LLM サーバー** - 個人やチームが、データとモデルを完全にコントロールしながら独自の LLM インフラを運用
2. **エンタープライズゲートウェイ** - 企業内での一元管理、アクセス制御、部門横断的な LLM リソースの監視
3. **クラウドプロバイダー統合** - OpenAI、Google、Anthropic の API を同一エンドポイント経由でシームレスにルーティング

### 対応エンドポイント

llmlb は OpenAI 互換の推論サーバーにリクエストをルーティングします：

| エンドポイントタイプ | 説明 |
|-------------------|------|
| **xLLM** | xLLM エンドポイント |
| **Ollama** | ローカル推論サーバー |
| **vLLM** | 高スループット推論エンジン |
| **LM Studio** | デスクトップ推論アプリケーション |
| **llama.cpp** | llama.cpp プロジェクトの `llama-server` |
| **OpenAI互換** | OpenAI API を実装する任意のサーバー |

### マルチモーダル対応

テキスト生成に加え、OpenAI 互換 API で以下の機能を提供：

- **音声合成（TTS）**: `/v1/audio/speech` - テキストから自然な音声を生成
- **音声認識（ASR）**: `/v1/audio/transcriptions` - 音声をテキストに変換
- **画像生成**: `/v1/images/generations` - テキストプロンプトから画像を生成

テキスト生成は **Responses API**（`/v1/responses`）を推奨します。Chat Completions は互換用途で残します。

## 主な特徴

- OpenAI 互換 API: `/v1/responses`（推奨）, `/v1/chat/completions`, `/v1/completions`, `/v1/embeddings`, `/v1/models`
- ロードバランシング: 利用可能なエンドポイントへTPS（Tokens Per Second）ベースで自動ルーティング
- ダッシュボード: `/dashboard` でエンドポイント、リクエスト履歴、ログ、モデルを管理
- エンドポイント管理: LM Studio、Ollama、vLLM、xLLM、llama.cpp等の外部推論サーバーをロードバランサーから一元管理
- モデル同期: 登録エンドポイントから `GET /v1/models` でモデル一覧を自動同期
- クラウドプレフィックス: `openai:`, `google:`, `anthropic:` を `model` に付けて同一エンドポイントでプロキシ
- Anthropic互換API: `POST /v1/messages` を受け付け、Claude Code のバックエンドとしても利用可能（[`docs/api-clients.md`](docs/api-clients.md#claude-code-から接続する) 参照）
- 自動アップデート: GitHub Releases検知→承認後にドレイン→再起動。スケジューリング（即時/アイドル/時刻指定）、自動＋手動ロールバック、DL進捗表示に対応

## ダッシュボード

ロードバランサーが `/dashboard` で提供します。

```text
http://localhost:32768/dashboard
```

### Playground ルート

- Endpoint Playground: `/dashboard/#playground/:endpointId`
  - `POST /api/endpoints/:id/chat/completions` を使って特定エンドポイントへ直接送信（JWT）
- LB Playground: `/dashboard/#lb-playground`
  - `GET /v1/models`, `POST /v1/chat/completions` を使ってロードバランサー経由で検証（APIキー）

## エンドポイント管理

ロードバランサーは外部の推論サーバー（LM Studio、Ollama、vLLM、xLLM、llama.cpp等）を「エンドポイント」として一元管理します。

### 対応エンドポイント

| タイプ | 説明 | ヘルスチェック |
|-------|------|---------------|
| **xLLM** | xLLM エンドポイント | `GET /v1/models` |
| **Ollama** | Ollamaサーバー | `GET /v1/models` |
| **LM Studio** | LM Studio サーバー | `GET /v1/models` |
| **vLLM** | vLLM推論サーバー | `GET /v1/models` |
| **llama.cpp** | llama.cpp の `llama-server` | `GET /v1/models` |
| **OpenAI互換** | その他のOpenAI互換API | `GET /v1/models` |

### エンドポイントタイプ自動判別

エンドポイント登録時に、サーバータイプが自動的に判別されます。

**判別優先度:**

1. **xLLM**: `GET /api/system` で `xllm_version` フィールドを検出
2. **LM Studio**: `GET /api/v1/models` と LM Studio 固有のメタデータを検出
3. **Ollama**: `GET /api/tags` が成功
4. **vLLM**: Server ヘッダーに "vllm" が含まれる
5. **llama.cpp**: Server ヘッダーに "llama.cpp" が含まれる、または `GET /v1/version` の `server` が `"llama.cpp"`
6. **OpenAI互換**: `GET /v1/models` が成功
7. **Unknown**: 判別不能（エンドポイントがオフラインの場合）

**タイプ別機能:**

| 機能 | xLLM | Ollama | LM Studio | vLLM | llama.cpp | OpenAI互換 |
|------|------|--------|-----------|------|-----------|-----------|
| モデルダウンロード | ✓ | ✓ | ✓ | - | - | - |
| モデルメタデータ取得 | ✓ | ✓ | ✓ | - | - | - |
| max_tokens自動取得 | ✓ | ✓ | ✓ | - | - | - |

### モデル操作

xLLM / Ollama / LM Studio エンドポイントでは、ロードバランサーからモデル操作を実行できます。

```bash
# ダウンロード開始
curl -X POST http://localhost:32768/api/endpoints/{id}/download \
  -H "Authorization: Bearer sk_your_api_key" \
  -H "Content-Type: application/json" \
  -d '{"model": "llama-3.2-1b"}'

# 進捗確認
curl "http://localhost:32768/api/endpoints/{id}/download/progress?model=llama-3.2-1b" \
  -H "Authorization: Bearer sk_your_api_key"
```

ダッシュボードからも「Download Model」ボタンでダウンロードを開始できます。

xLLM / Ollama / LM Studio エンドポイントでは、モデルのコンテキスト長などのメタデータを取得できます。

```bash
curl http://localhost:32768/api/endpoints/{id}/models/{model_id}/info \
  -H "Authorization: Bearer sk_your_api_key"
```

**レスポンス例:**

```json
{
  "model": "llama-3.2-1b",
  "context_length": 131072,
  "capabilities": ["text"]
}
```

### ダッシュボードからの登録

1. ダッシュボード → サイドメニュー「エンドポイント」
2. 「新規エンドポイント」をクリック
3. 名前とベースURLを入力（例: `http://192.168.1.100:11434`）
4. 「接続テスト」で疎通確認 → 「保存」

### REST APIからの登録

```bash
# エンドポイント登録
curl -X POST http://localhost:32768/api/endpoints \
  -H "Authorization: Bearer sk_your_api_key" \
  -H "Content-Type: application/json" \
  -d '{"name": "OllamaサーバーA", "base_url": "http://192.168.1.100:11434"}'

# エンドポイント一覧
curl http://localhost:32768/api/endpoints \
  -H "X-API-Key: sk_admin_scope_key"

# モデル同期
curl -X POST http://localhost:32768/api/endpoints/{id}/sync \
  -H "X-API-Key: sk_admin_scope_key"
```

### llama.cpp（`llama-server`）の接続例

[llama.cpp](https://github.com/ggml-org/llama.cpp) プロジェクトの `llama-server`
を OpenAI 互換 API・API キー付きで起動し、ダッシュボードまたは REST API から登録します。

```bash
# 例: ローカルの GGUF モデルをポート 8080 で公開
llama-server -m ./models/Llama-3.2-1B-Instruct-Q4_K_M.gguf \
  --host 0.0.0.0 --port 8080 --api-key sk_dev
```

llmlb は `Server` ヘッダー（`llama.cpp/...`）または `/v1/version` で
llama-server を自動検出し、chat / completions / embeddings を OpenAI 互換
パススルーでルーティングします。1 インスタンスあたり 1 モデル運用が基本です。

### ステータス遷移

- **pending**: 登録直後（ヘルスチェック待ち）
- **online**: ヘルスチェック成功
- **offline**: ヘルスチェック失敗
- **error**: 接続エラー

詳細は [CLAUDE.md](./CLAUDE.md) を参照。

## LLM アシスタント向け Assistant CLI

2026年2月17日以降、MCP サーバー npm パッケージ（`@llmlb/mcp-server`）は廃止されました。
現在は `llmlb` 本体の `assistant` サブコマンドを利用します。

### 主なコマンド

```bash
# 旧 execute_curl 相当
llmlb assistant curl --command "curl http://localhost:32768/v1/models"

# OpenAPI (JSON) を表示
llmlb assistant openapi

# APIガイドを表示
llmlb assistant guide --category overview
```

### Claude/Codex 連携ファイル

- Claude Code marketplace: `.claude-plugin/marketplace.json`
- Claude plugin: `.claude-plugin/plugins/llmlb-cli/plugin.json`
- Claude skillミラー: `.claude/skills/llmlb-cli-usage/SKILL.md`
- Codex skill: `.codex/skills/llmlb-cli-usage/SKILL.md`
- Codex `.skill` 出力先: `codex-skills/dist/`

```bash
python3 .codex/skills/.system/skill-creator/scripts/package_skill.py \
  .codex/skills/llmlb-cli-usage \
  codex-skills/dist
```

## インストールと起動

### 前提条件

- Linux/macOS/Windows x64 (GPU推奨、CPU推論も対応)
- Rust toolchain (nightly不要) と cargo
- Docker (任意、コンテナ利用時)
- CUDAドライバ (GPU使用時) - [CUDAセットアップ](#cudaセットアップnvidia-gpu)参照

### ビルド済みバイナリのインストール

[GitHub Releases](https://github.com/akiojin/llmlb/releases) からプラットフォーム別のバイナリをダウンロードできます。

| プラットフォーム | ファイル |
|-----------------|---------|
| Linux x86_64 | `llmlb-linux-x86_64.tar.gz` |
| macOS ARM64 (Apple Silicon) | `llmlb-macos-arm64.tar.gz`, `llmlb-macos-arm64.pkg` |
| macOS x86_64 (Intel) | `llmlb-macos-x86_64.tar.gz`, `llmlb-macos-x86_64.pkg` |
| Windows x86_64 | `llmlb-windows-x86_64.zip`, `llmlb-windows-x86_64-setup.exe` |

#### macOS での注意事項

macOS の `.pkg` インストーラーは署名されていないため、初回実行時にセキュリティ警告が表示されます。

**インストール方法:**

1. Finder で `.pkg` ファイルを右クリック → 「開く」を選択
2. 「開く」ボタンをクリックして続行

**または、ターミナルで quarantine 属性を削除:**

```bash
sudo xattr -d com.apple.quarantine llmlb-macos-*.pkg
```

### CUDAセットアップ（NVIDIA GPU）

NVIDIA GPU を使用する場合に必要なコンポーネント：

| コンポーネント | ビルド環境 | 実行環境 |
|--------------|-----------|---------|
| **CUDAドライバ** | 必須 | 必須 |
| **CUDA Toolkit** | 必須（`nvcc`用） | 不要 |

#### CUDAドライバのインストール

CUDAドライバは通常、NVIDIAグラフィックスドライバに含まれています。

```bash
# ドライバのインストール確認
nvidia-smi
```

`nvidia-smi` でGPU情報が表示されれば、ドライバはインストール済みです。

#### CUDA Toolkitのインストール（ビルド環境のみ）

CUDA対応ランタイムのビルド（`BUILD_WITH_CUDA=ON`）にのみ必要です。

**Windows:**

1. [CUDA Toolkit Downloads](https://developer.nvidia.com/cuda-downloads) からダウンロード
2. Windows → x86_64 → 11 → exe (local) を選択
3. インストーラーを実行（Express インストール推奨）
4. 新しいターミナルで確認: `nvcc --version`

**Linux (Ubuntu/Debian):**

```bash
# NVIDIAパッケージリポジトリを追加
wget https://developer.download.nvidia.com/compute/cuda/repos/ubuntu2204/x86_64/cuda-keyring_1.1-1_all.deb
sudo dpkg -i cuda-keyring_1.1-1_all.deb
sudo apt update

# CUDA Toolkitをインストール
sudo apt install cuda-toolkit-12-4

# PATHに追加（~/.bashrc に追記）
export PATH=/usr/local/cuda/bin:$PATH
export LD_LIBRARY_PATH=/usr/local/cuda/lib64:$LD_LIBRARY_PATH

# 確認
nvcc --version
```

**注意:** ビルド済みバイナリを実行するだけの環境（実行環境）では、CUDAドライバのみで
CUDA Toolkitは不要です。

### 1) Rustソースからビルド（推奨）
```bash
git clone https://github.com/akiojin/llmlb.git
cd llmlb
make quality-checks   # fmt/clippy/test/markdownlint 一式
cargo build -p llmlb --release
```
生成物: `target/release/llmlb`

### 2) Docker で起動
```bash
docker build -t llmlb:latest .
docker run --rm -p 32768:32768 --gpus all \
  -e OPENAI_API_KEY=... \
  llmlb:latest
```
GPUを使わない場合は `--gpus all` を外すか、`CUDA_VISIBLE_DEVICES=""` を設定。

### 3) 外部推論サーバー

llmlb 自体は推論サーバーを内包せず、外部 endpoint に接続します。利用したい
LM Studio / Ollama / vLLM / xLLM / OpenAI 互換サーバー側のセットアップは、それぞれの
製品ドキュメントに従ってください。

### 4) 基本設定

#### ロードバランサー（Rust）環境変数

| 環境変数 | デフォルト | 説明 |
|---------|-----------|------|
| `LLMLB_HOST` | `0.0.0.0` | バインドアドレス |
| `LLMLB_PORT` | `32768` | リッスンポート |
| `LLMLB_DATABASE_URL` | `sqlite:~/.llmlb/load balancer.db` | データベースURL |
| `LLMLB_DATA_DIR` | `~/.llmlb` | ログ/リクエスト履歴/自動アップデート（キャッシュ・payload）の基準ディレクトリ |
| `LLMLB_JWT_SECRET` | 自動生成 | JWT署名シークレット |
| `LLMLB_ADMIN_USERNAME` | `admin` | 初期管理者ユーザー名 |
| `LLMLB_ADMIN_PASSWORD` | - | 初期管理者パスワード |
| `LLMLB_LOG_LEVEL` | `info` | ログレベル |
| `LLMLB_LOG_DIR` | `~/.llmlb/logs` | ログ保存先 |
| `LLMLB_LOG_RETENTION_DAYS` | `7` | ログ保持日数。ファイルは UTC の 0 時に切り替わり、現在のファイルに加えて、過去の日次ファイルをこの数だけ残す（最小 1。再起動時はさらに 1 つ減ることがある） |
| `LLMLB_HEALTH_CHECK_INTERVAL` | `30` | ヘルスチェック間隔（秒） |
| `LLMLB_REQUEST_HISTORY_RETENTION_DAYS` | `7` | リクエスト履歴の保持日数（旧: `REQUEST_HISTORY_RETENTION_DAYS`） |
| `LLMLB_REQUEST_HISTORY_CLEANUP_INTERVAL_SECS` | `3600` | リクエスト履歴のクリーンアップ間隔（秒、旧: `REQUEST_HISTORY_CLEANUP_INTERVAL_SECS`） |
| `LLMLB_DEFAULT_EMBEDDING_MODEL` | `nomic-embed-text-v1.5` | 既定の埋め込みモデル（旧: `LLM_DEFAULT_EMBEDDING_MODEL`） |
| `LLMLB_SMTP_USERNAME` | - | 運用通知メールの SMTP ユーザー名（メール送信に必須。詳細は [docs/API.md](docs/API.md)） |
| `LLMLB_SMTP_PASSWORD` | - | 運用通知メールの SMTP パスワード（メール送信に必須。DB には保存しない） |
| `LLM_DEFAULT_EMBEDDING_MODEL` | `nomic-embed-text-v1.5` | 既定の埋め込みモデル（非推奨） |
| `REQUEST_HISTORY_RETENTION_DAYS` | `7` | リクエスト履歴の保持日数（非推奨） |
| `REQUEST_HISTORY_CLEANUP_INTERVAL_SECS` | `3600` | リクエスト履歴のクリーンアップ間隔（秒、非推奨） |

#### システムトレイ（Windows/macOS）

Windows 10+ / macOS 12+ ではシステムトレイに常駐します。ヘッドレスで起動したい場合は
`llmlb serve --no-tray` を利用してください。

#### 自動アップデート（通知 + 承認後に再起動）

llmlb はバックグラウンドで GitHub Releases を確認し（ベストエフォート、最大24時間キャッシュ）、
更新があればダッシュボードと（Windows/macOS）システムトレイに通知します。

更新を承認（`Restart to update`）すると、以下の順で適用します。

- 新規推論リクエスト（`/v1/*`）を 503 + `Retry-After` で拒否
- in-flight の推論リクエスト（ストリーミング含む）が完了するまで待機（ドレイン、最大300秒）
- 更新を適用して再起動

Windows の更新では既存のインストール先とインストールモードを維持します。
ユーザー単位のインストールは昇格なしで更新します。全ユーザー向けインストールで
管理者権限が必要な場合、ブラウザからの適用はサーバーを停止する前に案内して止めます。
サーバー上でインストーラを手動実行するか、llmlb を管理者として再起動してください。
ローカルトレイからの昇格待ちは60秒、インストーラ実行は300秒で期限切れになります。

更新の失敗理由と対処は管理者の Settings → History で確認できます
（`GET /api/system/update/history` は管理者の JWT が必要）。
ダッシュボードは Applying のまま5分経過するとサーバー確認を案内します。
ヘルパーの段階ログは `<LLMLB_DATA_DIR>/updates/<version>/helper.log`
（既定は `~/.llmlb/updates` 配下）に残ります。

**更新チャンネル:** 設定画面の「Update channel」で、更新の候補にする版を選びます。

- **Stable**（既定）: 正式版だけ
- **Release candidates**: 正式版と、確認が済んでいないRC版（`-rc.N`）のうち、最も新しいもの

切り替えられるのは全体管理者だけで（`GET/PUT /api/system/update/channel`）、変更は監査に残ります。
Stable に戻すと、RC版の候補と取得済みの配布物を破棄します。古い正式版へは下げません。
RC版の適用を予約している場合は、先に予約を取り消してください。

**アップデートスケジュール:**

- **即時（Immediate）**: 承認後すぐに適用（デフォルト）
- **アイドル時（On idle）**: 推論リクエストがゼロになったタイミングで自動適用
- **時刻指定（Scheduled）**: 日時を指定し、その時刻にドレインを開始して適用

ダッシュボードの設定モーダルまたはスケジューリングAPI
（`POST/GET/DELETE /api/system/update/schedule`）で設定できます。APIでは承認した版を `version` で
渡します。RC版では必須です。

**ロールバック:**

- **自動**: 更新適用後、新プロセスを30秒間監視し、ヘルスチェック無応答で `.bak` から自動復元
- **手動**: ダッシュボードの「Rollback」ボタンまたは `POST /api/system/update/rollback`
  で `.bak` バックアップから復元（バックアップ存在時のみ）
- **制限**: 戻るのはプログラムだけで、データベースは戻りません。更新でデータベースが変わった場合、
  前の版は起動しません。更新の前にデータベースの控えを取ってください

**ダウンロード進捗:** ダッシュボードにリアルタイムのプログレスバー（バイト数＋パーセント）を表示します。

自動適用方式は OS/インストール形態により分岐します。

- ポータブル配置: 実行ファイルを置換（配置先が書き込み可能な場合）
- macOS `.pkg` / Windows `-setup.exe`: インストーラ実行（Windows の権限不足時は上記の手動対処を案内）
- Linux の書き込み不可配置: 自動適用は非対応（GitHub Releases から手動更新）

詳細は [CLAUDE.md](./CLAUDE.md) を参照。

クラウドAPI:

- `OPENAI_API_KEY`, `GOOGLE_API_KEY`, `ANTHROPIC_API_KEY`

#### 外部推論サーバー

外部推論サーバー側の環境変数・設定は、登録対象のサーバーごとのドキュメントを参照してください。

## 利用方法（OpenAI互換エンドポイント）

### 基本
- `POST /v1/responses`（推奨）
- `POST /v1/chat/completions`（互換）
- `POST /v1/completions`
- `POST /v1/embeddings`

### 画像生成例
```bash
curl http://localhost:32768/v1/images/generations \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk_api_key" \
  -d '{
    "model": "stable-diffusion/v1-5-pruned-emaonly.safetensors",
    "prompt": "A white cat sitting on a windowsill",
    "size": "512x512",
    "n": 1,
    "response_format": "b64_json"
  }'
```

### モデルの capability

登録済みモデルは単一の `type`（`llm` / `embedding` / `speech_to_text` / `text_to_speech` / `image_generation`）と、リストとして保持される capability の集合を持ちます。1つのモデルが複数の capability を持つことも（例：テキスト生成＋画像生成）、1つだけを持つことも（例：画像生成のみ）あります。

| Capability | 対応API |
|------------|---------|
| `TextGeneration` | `POST /v1/chat/completions`、`POST /v1/completions` |
| `ImageGeneration` | `POST /v1/images/generations` |
| `ImageInput` | `POST /v1/chat/completions` の画像入力（`image_url`） |
| `TextToSpeech` | `POST /v1/audio/speech` |
| `SpeechToText` | `POST /v1/audio/transcriptions` |
| `Embedding` | `POST /v1/embeddings` |

- capability が明示されていない場合は、type からデフォルトの capability が1つ推定されます（例：`llm` → `TextGeneration`、`image_generation` → `ImageGeneration`）。
- 後方互換のため、capability リストが空のモデルは `TextGeneration` のみ対応とみなされます。
- 各APIは必要な capability を検証しますが、対象は登録済みモデルだけです。未登録のモデル名はバックエンドへそのまま転送され、成否はバックエンド側の判断になります。
  - `POST /v1/chat/completions` は `TextGeneration` が必要です（検証エラー：`Model '<name>' does not support text generation`）。画像入力を含むリクエストでは `ImageInput` も必要ですが、エンドポイントがそのモデルの `image_input` を申告していれば不要です。
  - 登録したエンドポイントが提供するモデルでは、画像入力を含むリクエストは、そのモデルの `image_input` を申告しているエンドポイントにだけ送られます。申告しているエンドポイントが停止中のものだけの場合は HTTP 503 になり、その旨がメッセージに示されます。稼働中・停止中を問わず申告しているエンドポイントがなく、モデルを提供する稼働中のエンドポイントが1つ以上ある場合は HTTP 400（`Model '<name>' does not support image input: ...`）になります。クラウドモデル（`openai:...` など）はこの確認の対象外で、そのままプロバイダーへ転送されます。
  - `POST /v1/images/generations` は `ImageGeneration` が必要です（`Model '<name>' does not support image generation`）。
  - `POST /v1/audio/transcriptions` は `SpeechToText`（`Model '<name>' does not support speech-to-text`）、`POST /v1/audio/speech` は `TextToSpeech`（`Model '<name>' does not support text-to-speech`）が必要です。
- `GET /v1/models` では capability が Azure 形式の真偽値（`chat_completion`、`image_generation`、`image_input` 等）で公開され、`type` / `capability` / `supported_api` で絞り込みできます（「API 仕様」の `GET /v1/models` の説明を参照）。
- 画像入力への対応は、エンドポイントの申告をもとにモデル同期で登録されます。参照するのは `GET /v1/models` の `capabilities` / `supported_apis` / `architecture.input_modalities`（Strata・llama.cpp を含む）と、LM Studio・Ollama のモデルメタデータです。エンドポイントごとの登録結果は `GET /api/endpoints/{id}/models` で確認できます。バックエンドの設定を変えたときは `POST /api/endpoints/{id}/sync` を実行してください。`GET /v1/models?supported_api=image_input` は集約した一覧です。稼働中の提供先があるモデルだけを載せ、登録済みモデルの情報にある能力も含みます。
- エンドポイント側にも別の capability（`chat_completion` / `embeddings` / `image_generation` / `audio_transcription` / `audio_speech`）があります。画像生成のバックエンド選択はエンドポイント側の capability で行われ、モデル側の検証とは別軸です。

### 画像生成の仕様

llmlb は OpenAI Images API 互換のインターフェースを提供し、画像生成バックエンドのエンドポイントへ転送します。画像生成は非ストリーミングの単一レスポンスで、選択されたエンドポイントの `inference_timeout_secs` が全体のタイムアウト上限になります。

#### エンドポイント

| メソッド | パス | 内容 | 認証 |
|----------|------|------|------|
| POST | `/v1/images/generations` | テキストから画像生成（JSON） | APIキー（`openai.inference`） |
| POST | `/v1/images/edits` | 画像編集・インペインティング（multipart/form-data） | APIキー（`openai.inference`） |
| POST | `/v1/images/variations` | 画像バリエーション生成（multipart/form-data） | APIキー（`openai.inference`） |
| POST | `/api/dashboard/playground/images/generations` | LB Playground 用。`/v1/images/generations` と同じ検証・バックエンド選択を行う | JWT（ダッシュボードセッション） |
| POST | `/api/endpoints/:id/images/generations` | エンドポイント別 Playground 用プロキシ。リクエストボディを指定エンドポイントの `/v1/images/generations` へそのまま転送し、応答を返す（エンドポイントがオンラインでない場合は 503） | JWT のみ |

#### リクエストパラメータ（`/v1/images/generations`、JSON）

| パラメータ | 必須 | デフォルト | 備考 |
|------------|------|------------|------|
| `model` | 必須 | — | モデル名。登録済みモデルは `ImageGeneration` capability が必要（「モデルの capability」参照） |
| `prompt` | 必須 | — | 空文字は不可 |
| `n` | 任意 | `1` | 生成枚数。1〜10 |
| `size` | 任意 | `1024x1024` | `256x256` / `512x512` / `1024x1024` / `1792x1024` / `1024x1792` のいずれか |
| `quality` | 任意 | `standard` | `standard` / `hd` |
| `style` | 任意 | `vivid` | `vivid` / `natural` |
| `response_format` | 任意 | `url` | `url` / `b64_json` |
| `negative_prompt` | 任意 | — | Stable Diffusion 拡張。そのまま転送される |
| `seed` | 任意 | — | Stable Diffusion 拡張。そのまま転送される |
| `steps` | 任意 | — | Stable Diffusion 拡張。そのまま転送される |

`POST /v1/images/edits` と `POST /v1/images/variations` は `multipart/form-data` です。

- edits：`image`（必須、PNG、最大4MB）、`prompt`（必須）、`mask`（任意、PNG）、`model`（任意、デフォルトは `stable-diffusion-xl`）、`n`、`size`、`response_format`
- variations：`image`（必須、PNG、最大4MB）、`model`（任意、デフォルトは `stable-diffusion-xl`）、`n`、`size`、`response_format`
- generations と異なり、edits と variations では llmlb はモデルの capability を検証せず、選択したバックエンドへそのまま転送します。

#### バックエンド選択

- 転送先は、`image_generation` のエンドポイント capability を持つオンラインのエンドポイントから1つ選ばれます。
- 既知の制限：現行の選択はエンドポイント capability のみで行われ、要求されたモデルでは絞り込まれていません。そのため、要求モデルを提供していない画像生成対応エンドポイントへ転送されることがあります（Issue #1008 で追跡中）。
- 既知の制限：`/v1/images/*` の経路では、選択されたエンドポイントの API キーはバックエンドへ転送されません（Issue #1008 で追跡中）。エンドポイント別 Playground プロキシ（`/api/endpoints/:id/images/generations`）では、エンドポイントの API キーが Bearer トークンとして付与されます。

#### エラー仕様

エラーは OpenAI 互換形式 `{"error": {"message": ..., "type": ..., "code": ...}}` で返ります（`code` は HTTP ステータスコード）。

| ステータス | type | 条件 | メッセージ |
|------------|------|------|------------|
| 400 | `invalid_request_error` | `prompt` が空（generations） | `Prompt is required` |
| 400 | `invalid_request_error` | `n` が 1〜10 の範囲外（generations） | `n must be between 1 and 10` |
| 400 | `invalid_request_error` | 登録済みモデルに `ImageGeneration` capability が無い（generations） | `Model '<name>' does not support image generation` |
| 400 | `invalid_request_error` | `image` フィールドが無い（edits、variations） | `Missing required field: image` |
| 400 | `invalid_request_error` | `prompt` フィールドが無い（edits） | `Missing required field: prompt` |
| 400 | `invalid_request_error` | 画像ファイルが 4MB を超過（edits、variations） | `Image file exceeds maximum size of 4MB` |
| 503 | `invalid_request_error` | 選択したバックエンドへ接続できない（generations） | `Failed to contact image generation backend: <詳細>` |
| 503 | `invalid_request_error` | 選択したバックエンドへ接続できない（edits） | `Failed to contact image edit node: <詳細>` |
| 503 | `invalid_request_error` | 選択したバックエンドへ接続できない（variations） | `Failed to contact image variation node: <詳細>` |
| 503 | `service_unavailable` | 画像生成 capability を持つオンラインのエンドポイントが無い | `Service temporarily unavailable`（内部エラー詳細：`No endpoints available with image generation capability`） |

### クラウドモデルプレフィックス
- 付けるだけでクラウド経路に切替: `openai:`, `google:`, `anthropic:`（`ahtnorpic:` も許容）
- 例: `model: "openai:gpt-4o"` / `model: "google:gemini-1.5-pro"` / `model: "anthropic:claude-3-opus"`
- 転送時にプレフィックスは除去され、クラウドAPIへそのまま送られます。
- プレフィックスなしのモデルは従来どおりローカルLLMにルーティングされます。

### ストリーミング
- `stream: true` でクラウドSSE/チャンクをそのままパススルー。

### メトリクス
- `GET /api/metrics/cloud` （Prometheus text）
  - `cloud_requests_total{provider,status}`
  - `cloud_request_latency_seconds{provider}`
- `GET /api/metrics/cloud/export?format=json|csv&days=1..90`（provider × UTC日次の集計 export）
  - 対象 provider: `openai` / `google` / `anthropic`
  - フィールド: `date, provider, request_count, success_count, error_count, avg_latency_ms, p95_latency_ms`
  - `format` 既定は `json`、`days` 既定は `90`。90日を超えるデータは保持しない

## アーキテクチャ

LLM Load Balancer は、登録済みの推論 endpoint にリクエストを振り分け、必要に応じて
モデルプレフィックス経由でクラウド LLM プロバイダーにもプロキシします。

### コンポーネント
- **LLM Load Balancer (Rust)**: OpenAI 互換のトラフィックを受信し、パスを選択してリクエストをプロキシします。ダッシュボード、メトリクス、管理 API を公開します。
- **Registered Endpoints**: LM Studio、Ollama、vLLM、xLLM、その他の OpenAI 互換サーバーを登録して利用します。
- **Cloud Proxy**: モデル名が `openai:`, `google:`, `anthropic:` で始まる場合、ロードバランサーは対応するクラウド API に転送します。
- **Storage**: ロードバランサーのメタデータ用の SQLite。モデル実体は各 endpoint または registry source 側に存在します。
- **Observability**: Prometheus メトリクス、構造化ログ、ダッシュボード統計。

### システム構成

![システム構成](docs/diagrams/architecture.readme.ja.svg)

Draw.ioソース: `docs/diagrams/architecture.drawio`（Page: システム構成 (README.ja.md)）

### リクエストフロー
```
Client
  │ POST /v1/chat/completions
  ▼
LLM Load Balancer (OpenAI-compatible)
  ├─ Prefix? → Cloud API (OpenAI / Google / Anthropic)
  └─ No prefix → Scheduler → Registered Endpoint
                                 └─ Inference → Response
```

### モデル同期（push配布なし）

- llmlbからランタイムへの push 配布は行いません。
- ランタイムはモデルをオンデマンドで次の順に解決します。
  - ローカルキャッシュ（`LLM_RUNTIME_MODELS_DIR`）
  - 許可リスト内の外部ダウンロード（Hugging Face など、`LLM_RUNTIME_ORIGIN_ALLOWLIST`）
  - ロードバランサーのマニフェスト参照（`GET /api/models/registry/:model_name/manifest.json`）

### スケジューリングとヘルスチェック
- エンドポイントは `/api/endpoints` を介して登録します（ダッシュボードまたはAPI）。CPU のみのエンドポイントも対応しています。
- ヘルスチェックは push ではなく pull 型です。llmlb が定期的にエンドポイントをプローブし、状態/レイテンシを更新してロードバランシングに利用します。
- ダッシュボードには `*_key_present` フラグが表示され、オペレーターはどのクラウドキーが設定されているかを確認できます。

## トラブルシューティング

### 起動時に GPU が見つからない
- 確認: `nvidia-smi` または `CUDA_VISIBLE_DEVICES`
- 環境変数で無効化: ランタイム側 `LLM_ALLOW_NO_GPU=true`（デフォルトは禁止）
- それでも失敗する場合は NVML ライブラリの有無を確認

### クラウドモデルが 401/400 を返す
- ロードバランサー側で `OPENAI_API_KEY` / `GOOGLE_API_KEY` / `ANTHROPIC_API_KEY` が設定されているか確認
- ダッシュボード `/api/dashboard/stats` の `*_key_present` が false なら未設定
- プレフィックスなしモデルはローカルにルーティングされるので、クラウドキーなしで利用したい場合はプレフィックスを付けない

### ポート競合で起動しない
- llmlb: `LLMLB_PORT` を変更（例: `LLMLB_PORT=18080`）
- ランタイム: `LLM_RUNTIME_PORT` または `--port` で変更

### SQLite ファイル作成に失敗
- `LLMLB_DATABASE_URL` のパス先ディレクトリの書き込み権限を確認
- Windows の場合はパスにスペースが含まれていないか確認

### ダッシュボードが表示されない
- ブラウザキャッシュをクリア
- バンドル済み静的ファイルが壊れていないか `cargo clean` → `cargo run` を試す
- リバースプロキシ経由の場合は `/dashboard/*` の静的配信設定を確認

### OpenAI互換APIで 503 / モデル未登録
- オンラインのエンドポイントが存在しない場合 503 を返すことがあります。エンドポイントの起動/モデルロードを待つか、`/api/dashboard/endpoints` または `/api/endpoints` で状態を確認
- モデル指定がローカルに存在しない場合、ランタイムが自動プルするまで待機

### ログが多すぎる / 少なすぎる
- 環境変数 `LLMLB_LOG_LEVEL` または `RUST_LOG` で制御（例: `LLMLB_LOG_LEVEL=info` または `RUST_LOG=llmlb=debug`）
- ランタイムのログは `spdlog` で出力。構造化ログは `tracing_subscriber` でJSON設定可

## モデル管理（Hugging Face, safetensors / GGUF）

- オプション環境変数: レートリミット回避に `HF_TOKEN`、社内ミラー利用時は `HF_BASE_URL` を指定します。
- Web（推奨）:
  - ダッシュボード → **Models** → **Register**
  - `format` を選択します: `safetensors`（ネイティブエンジン） または `gguf`（GGUF 対応 endpoint 向け）
    - 同一repoに safetensors と GGUF が両方ある場合、`format` は必須です。
    - safetensors のテキスト生成はネイティブエンジンがある場合のみ対応します
      （safetensors.cppはMetal/CUDA対応）。GGUFのみのモデルは `gguf` を選択してください。
  - Hugging Face repo（例: `nvidia/NVIDIA-Nemotron-3-Nano-30B-A3B-BF16`）またはファイルURLを入力します。
  - `format=gguf` の場合:
    - 目的の `.gguf` を `filename` で直接指定するか、`gguf_policy`（`quality` / `memory` / `speed`）で siblings から自動選択します。
  - `format=safetensors` の場合:
    - HFスナップショットに `config.json` と `tokenizer.json` が必要です。
    - シャーディングされている場合は `.index.json` が必要です。
    - gpt-oss は公式GPUアーティファクトを優先します:
      `model.metal.bin` などが提供されている場合は、対応バックエンドで実行キャッシュとして利用します。
    - Windows は CUDA ビルド（`BUILD_WITH_CUDA=ON`）が必須です。DirectML は非対応です。
  - ロードバランサーは **メタデータ + マニフェストのみ** を保持します（バイナリは保持しません）。
  - モデルIDは Hugging Face の repo ID（例: `org/model`）です。
  - `/v1/models` は、ダウンロード中/待機中/失敗も含め `lifecycle_status` と `download_progress` を返します。
  - ランタイムはモデルをプッシュ配布されず、オンデマンドで取得します:
  - `GET /api/models/registry/:model_name/manifest.json`
- API:
  - `POST /api/models/register` (`repo` と任意の `filename`)
- `/v1/models` は登録済みモデルを返し、`ready` はランタイム同期に基づきます。

## API 仕様

### 認証・権限

#### ユーザー（JWT）

| ロール | 権限 |
|-------|------|
| `admin` | `/api` 管理系 API とダッシュボード機能にフルアクセス |
| `viewer` | ダッシュボード閲覧とエンドポイントREADのみ（管理操作は 403） |

#### ユーザー登録申請

登録画面または `POST /api/auth/register` にメール形式の username と password を送ると、
`202` と `status: "pending"` が返ります。承認待ち申請として保存され、承認前はログインや
API キー発行ができません。管理者は Manage Users で申請を承認・却下できます。
承認時には admin / viewer（初期値は viewer）に加え、有効な組織と組織ロールを1組選びます。後からのロール変更にも対応し、
最後の管理者は降格・削除できません。未処理申請の上限は 100 件です。

管理 API は `GET /api/registration-requests`、
`POST /api/registration-requests/:id/approve`（`role`、`organization_id`、`organization_role` が必須）、
`DELETE /api/registration-requests/:id` です。承認・却下は全体管理者のJWTに限り、一覧は `users.manage` キーでも取得できます。
所属指定がないと400で申請は残ります。有効な組織がなければ作成または復元してから再試行してください。
所属のあるユーザーの削除は409になります。最後の組織管理者には後任を置き、全所属を解除してから削除します。
移行済みDBでは旧版を起動できません。[切替と復旧の手順](docs/authentication.md#organization-schema-upgrade)を事前に確認してください。
新規申請は設定済みの管理者通知メール経路でも通知します。メール未設定でも申請は保存されます。
6.4.0 で廃止した登録用招待コードと組織への招待は別の仕組みです。

#### APIキー（permissions）

| 権限 | 目的 |
|---|---|
| `openai.inference` | OpenAI互換推論API（`POST /v1/*`、ただし`/v1/models*`を除く） |
| `openai.models.read` | OpenAI互換モデル一覧（`GET /v1/models*`） |
| `endpoints.read` | エンドポイントREAD（`GET /api/endpoints*`） |
| `endpoints.manage` | エンドポイントWRITE（`POST/PUT/DELETE /api/endpoints*`, `POST /api/endpoints/:id/test`, `POST /api/endpoints/:id/sync`, `POST /api/endpoints/:id/download`） |
| `users.manage` | ユーザー管理と登録申請一覧（`/api/users*`、`GET /api/registration-requests`） |
| `models.manage` | モデル登録/削除（`POST /api/models/register`, `DELETE /api/models/*`） |
| `registry.read` | モデルレジストリ/一覧（`GET /api/models/registry/*`, `GET /api/models`, `GET /api/models/hub`） |
| `logs.read` | エンドポイントログ（`GET /api/endpoints/:id/logs`） |
| `metrics.read` | メトリクス（`GET /api/metrics/cloud`, `GET /api/metrics/cloud/export`） |

APIキーの発行・変更・失効は全体管理者だけがJWTで行います。キーは1つのアカウントと1つの組織に属し、
有効期限（1〜365日）が必須です。平文は発行時の応答にだけ含まれます。

- `GET /api/me/api-keys`（全キーの一覧）
- `POST /api/me/api-keys`（`name`、`kind`、`user_id`、`organization_id`、`permissions`、
  `expires_in_days` がすべて必須）
- `PUT /api/me/api-keys/:id`（名前と有効期限の変更）
- `DELETE /api/me/api-keys/:id`（失効。記録は一覧に残ります）
- `POST /api/service-accounts`（サービス用アカウントの作成）
- `POST /api/users/:id/disable`（アカウントの無効化。キーとセッションが止まります）

組織管理者は自分の組織のキーを一覧でき、有効な共用キーを停止できます。

- `GET /api/organizations/:id/api-keys`
- `POST /api/organizations/:id/api-keys/:key_id/stop`

キーが止まる条件と、組織への帰属を導入する前に発行したキーの扱いは
[認証の説明](docs/authentication.md#attribution-and-management)を参照してください。

**補足**:
- `/api/auth/login` は無認証で、JWTをHttpOnly Cookieに設定します（Authorizationヘッダーも利用可）。
- ユーザー名はメールIDです（`POST /api/users` / `PUT /api/users/:id` はそれ以外の形式を 400 で拒否）。
- `PUT /api/auth/change-password` は `current_password` と `new_password` が必須です（JWT必須）。
- `POST /api/auth/forgot-password`（無認証）はパスワード再設定の申請を記録し、
  アカウントの有無に関わらず常に 202 を返します。運用通知のメールと公開URLを設定していれば、
  ログイン名のメールアドレスへ再設定のリンクを送ります。それ以外は、管理者がダッシュボードの Users で
  対象ユーザーを編集して新しいパスワードを設定し、本人に伝えます。本人はサインイン後に変更してください。
  パスワードを設定すると、そのユーザーの既存セッションは無効化されます。
- `POST /api/auth/reset-password`（無認証）はトークンと新パスワードでパスワードを更新します。
  トークンは期限付きで、1回限り有効です。
- Cookie認証で変更系操作を行う場合は、`llmlb_csrf` Cookieの値を `X-CSRF-Token` ヘッダーで送信します。
- Cookie認証の変更系操作では Origin/Referer が同一オリジンである必要があります。
- API認証は常に必須です。無認証（匿名）モードはなく、未認証リクエストは 401 を返します。
  初回起動時に管理者アカウントを作成します（`ADMIN_PASSWORD` または対話式）。
- `/api/dashboard/*` は JWTのみ（APIキー不可）です。
- `/v1/*` は APIキー必須（permissionsに応じて 403/401）です。
- デバッグビルドでは `sk_debug*` 系 API キーが利用可能（`docs/authentication.md` 参照）。

### ロードバランサー（Load Balancer）

#### OpenAI 互換（API キー認証）

- POST `/v1/chat/completions`
- POST `/v1/completions`
- POST `/v1/embeddings`
- POST `/v1/responses`（推奨）
- POST `/v1/audio/transcriptions`
- POST `/v1/audio/speech`
- POST `/v1/images/generations`
- POST `/v1/images/edits`
- POST `/v1/images/variations`
- GET `/v1/models`（API キー）
- GET `/v1/models/:model_id`（API キー）

`GET /v1/models` は任意のクエリでモデル一覧を絞り込めます。
指定しなければ従来と同じレスポンスを返し、異なるパラメータは AND で結合します。
各モデルのフィールドと並び順は変わりません。

| パラメータ | 条件 |
|------------|------|
| `type` | 用途別の `llm` / `tts` / `stt` / `image` / `vision` / `embedding`。カンマ区切りは OR |
| `capability` | 能力の boolean フィールド名。カンマ区切りは AND |
| `supported_api` | `supported_apis` の完全一致。`chat_completions` / `responses` / `embeddings` / `image_input` / `image_generation` |
| `ready` | `true` / `false` |
| `endpoint_id` | モデルを提供するエンドポイントの UUID |
| `owned_by` | 所有者の完全一致 |
| `q` | `id` / `canonical_name` / `aliases` の大文字小文字を区別しない部分一致 |

`type` の対応能力は、`llm` → `chat_completion`、`tts` → `text_to_speech`、
`stt` → `speech_to_text`、`image` → `image_generation`、`vision` → `image_input`、
`embedding` → `embeddings` です。`capability` と併用すると AND で結合します。
指定可能な能力は `chat_completion` / `completion` / `embeddings` / `fine_tune` /
`inference` / `text_to_speech` / `speech_to_text` / `image_generation` / `image_input` です。

`capabilities` がない行（クラウドモデルを含む）は `supported_apis` から判定します。
`chat_completions` は `chat_completion` と `completion` に対応し、`embeddings` /
`image_input` / `image_generation` は同名能力に対応します。
`responses` 単独からは能力を導出せず、導出できない能力は不一致となります。
明示された能力の boolean 値がある場合は、そちらを正とします。
未知の `type` / `capability` / `supported_api`、空の type/capability リスト、
不正な boolean / UUID は HTTP 400 の `invalid_request_error` を返します。
一覧は従来どおり利用可能なモデルのみを含むため、現状 `ready=false` は空配列を返します。
`/api/models` と `/api/models/hub` は対象外です。

例（API キー認証が必要）:

```http
GET /v1/models?type=tts
GET /v1/models?type=tts,stt
GET /v1/models?capability=chat_completion,image_input&ready=true
GET /v1/models?supported_api=embeddings&owned_by=example&q=embed
```

#### エンドポイント管理

- POST `/api/endpoints`（登録、JWT: admin / APIキー: `endpoints.manage`）
- GET `/api/endpoints`（一覧、JWT: admin/viewer / APIキー: `endpoints.read`）
- GET `/api/endpoints?type=xllm`（タイプフィルター、JWT: admin/viewer / APIキー: `endpoints.read`）
- GET `/api/endpoints/:id`（詳細、JWT: admin/viewer / APIキー: `endpoints.read`）
- GET `/api/endpoints/:id/models`（モデル一覧、JWT: admin/viewer / APIキー: `endpoints.read`）
- PUT `/api/endpoints/:id`（更新、JWT: admin / APIキー: `endpoints.manage`）
- DELETE `/api/endpoints/:id`（削除、JWT: admin / APIキー: `endpoints.manage`）
- POST `/api/endpoints/:id/test`（接続テスト、JWT: admin / APIキー: `endpoints.manage`）
- POST `/api/endpoints/:id/sync`（モデル同期、JWT: admin / APIキー: `endpoints.manage`）
- POST `/api/endpoints/:id/download`（モデルダウンロード、xLLM / Ollama / LM Studio、JWT: admin / APIキー: `endpoints.manage`）
- GET `/api/endpoints/:id/download/progress`（ダウンロード進捗、JWT: admin/viewer / APIキー: `endpoints.read`）
- GET `/api/endpoints/:id/models/:model/info`（モデルメタデータ、xLLM / Ollama / LM Studio、JWT: admin/viewer / APIキー: `endpoints.read`）

#### モデル管理

- GET `/api/models`（登録済みモデル一覧、JWT: admin / APIキー: `registry.read`）
- GET `/api/models/hub`（対応モデル一覧+ステータス、JWT: admin / APIキー: `registry.read`）
- POST `/api/models/register`（JWT: admin / APIキー: `models.manage`）
- DELETE `/api/models/*model_name`（JWT: admin / APIキー: `models.manage`）
- GET `/api/models/registry/:model_name/manifest.json`（APIキー: `registry.read`）

#### ダッシュボード/監視

- `/api/dashboard/*` は JWT のみ（APIキー不可）
- GET `/api/dashboard/overview`
- GET `/api/dashboard/stats`
- GET `/api/dashboard/endpoints`
- GET `/api/dashboard/models`
- GET `/api/dashboard/metrics/:runtime_id`
- GET `/api/dashboard/request-history`（legacy）
- GET `/api/dashboard/request-responses`
- GET `/api/dashboard/request-responses/:id`
- GET `/api/dashboard/request-responses/export`
- GET `/api/dashboard/stats/tokens`
- GET `/api/dashboard/stats/tokens/daily`
- GET `/api/dashboard/stats/tokens/monthly`
- GET `/api/dashboard/logs/lb`（管理者のみ）
- GET / PUT `/api/dashboard/notifications`（運用通知の設定・状態・宛先、JWT: admin のみ）
- GET / PUT `/api/dashboard/public-url`（メールのリンクに使う公開URLと、再設定メールの状態、JWT: admin のみ）
- GET / PUT `/api/system/update/channel`（更新チャンネル。`stable` / `release_candidates`、JWT: admin のみ）
- GET `/api/metrics/cloud`（JWT: admin / APIキー: `metrics.read`）
- GET `/api/metrics/cloud/export`（JWT: admin / APIキー: `metrics.read`）
- GET `/api/endpoints/:id/logs`（JWT: admin / APIキー: `logs.read`）
- POST `/api/endpoints/:id/chat/completions`（Endpoint Playground 用、JWTのみ）
- GET `/dashboard/*`

注記:
- `POST /api/endpoints/:id/chat/completions` は Endpoint Playground（`#playground/:endpointId`）専用です。
- LB Playground（`#lb-playground`）は OpenAI 互換API（`/v1/models`, `/v1/chat/completions`）を利用し、APIキー認証は必須化されている場合のみ適用されます。

### ランタイム（Runtime）

#### OpenAI 互換

- GET `/v1/models`
- POST `/v1/chat/completions`
- POST `/v1/completions`
- POST `/v1/embeddings`

#### 運用

- GET `/health`
- GET `/startup`
- GET `/metrics`
- GET `/metrics/prom`
- GET `/api/logs?tail=200`
- GET `/log/level`
- POST `/log/level`

## 開発

詳細な開発ガイドライン、テスト手順、貢献フローについては [CLAUDE.md](./CLAUDE.md) を参照。

```bash
# 品質チェック一式
make quality-checks
```

### 仕様と作業の管理

- **仕様**: GWT の Specs で管理し、[`specs/`](./specs/) に `specs/<領域>/<ID>.json` として置きます。
- **残タスクと進捗**: GitHub Issue で管理します。
- **過去の議論**: 移行元の `gwt-spec` Issue に履歴として残しています。
  現行の仕様ファイルとの対応は [`specs/MIGRATION.md`](./specs/MIGRATION.md) を参照してください。

更新手順は [CLAUDE.md の「仕様ファイル管理」](./CLAUDE.md#仕様ファイル管理)を参照してください。

### Strata / Project Maya の実サーバー識別スモークテスト

実 upstream に対する識別、認証付き登録、永続化を検証する任意テストを用意しています。
実行手順、フィクスチャの由来、対応環境は
[開発ガイド](DEVELOPMENT.md#live-endpoint-detection-smoke-tests)を参照してください。

### PoC

- gpt-oss（自動）: `make poc-gptoss`
- gpt-oss (macOS / Metal): `make poc-gptoss-metal`
- gpt-oss (Linux / CUDA, GGUF・実験扱い): `make poc-gptoss-cuda`
  - `tmp/poc-gptoss-cuda/` にログと作業用ディレクトリを作成します

補足:
- gpt-oss-20b は safetensors（index + shards + config/tokenizer）を正本とします。
- GPU必須（macOS=Metal / Windows=CUDA）。Linux/CUDAは実験扱いです。

Dashboard を更新する場合:

```bash
pnpm install
pnpm --filter @llmlb/dashboard build
```

## ライセンス

MIT License

## 貢献

Issue、Pull Request をお待ちしています。

詳細な開発ガイドラインは [CLAUDE.md](./CLAUDE.md) を参照してください。
