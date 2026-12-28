# Maa'un

「Maa'un」は、日本株の「割安で増配が期待できる銘柄」を探すためのダッシュボード（stock.insight.maa-un.com）。
このリポジトリは公開前提です。キーやトークンの値は絶対にコミットしないでください。

## 概要

株式・REIT・ETFの上場銘柄を対象に、次を日次で実行します。

1. JPXの一覧から銘柄マスタを同期し、J-Quants から終値・分割・財務・配当予想を前回の続きから取得
2. EDINET から有報・半期報告書の配当方針、有報の事業内容・株主優待・売上構成、投資法人の借入・物件情報を取得
3. 指標を計算して D1 に保存し、取得した原本は R2 に保存
4. 条件を満たす日は AI レコメンドを生成し、REIT 取得・AI 分析・J-REIT 定量評価を `reit-batch` workflow で実行

画面ではスクリーニング・銘柄詳細・ポートフォリオ・AIレコメンドを提供し、J-REITランキング（REIT分析を含む）はスクリーニングのREITタブに表示します。提供機能とデータ範囲の正本は [docs/01](docs/01_requirements.md)、バッチの流れは [docs/13](docs/13_batch_operations.md) です。

## 構成（クリーンアーキテクチャ）

| crate | 役割 | 外部依存 |
| --- | --- | --- |
| `domain` | 指標・配当方針・銘柄コード・権限・ランキングなど、外部基盤に依存しない計算 | なし |
| `usecase` | 認証・検索・ポートフォリオ・AI生成・テーマ・日次計算の処理と入出力ポート | なし |
| `adapter-batch` | 外部データ（JPX・J-Quants・EDINET）の取得・解析、D1 HTTP アクセス、REIT の資料検索・AI評価 | reqwest, tokio(time), zip, serde_json |
| `batch-cli` | GitHub Actions で動くバッチの入口 | tokio |
| `adapter-cf` | Worker 用: D1、Clerk JWT 検証・ユーザー取得、Workers AI | worker（wasm32 のみ）, serde |
| `api-worker` | 画面向け API（workers-rs のルーター）。wasm32 専用 | worker, serde_json |

依存は最小限にしています。追加する場合は理由をこの表に書いてください。

## 画面（web/）

React + Vite + TypeScript、UI は shadcn/ui（使う部品だけ `web/src/components/ui` に取り込み）、ログインは Clerk の React SDK。画面は API Worker と同じオリジン（Workers の静的アセット）から配信し、`/api/*` だけ Worker を通します。セキュリティヘッダー（CSP など）は `web/public/_headers` にあります。

Node は 22.23.3（`.nvmrc`）。Volta を使っている場合、pnpm をこのバージョンで動かすには `VOLTA_FEATURE_PNPM=1` が必要です（古い Node だと Vite のネイティブ部品が入りません）。

```sh
cd web
pnpm install
pnpm lint && pnpm typecheck && pnpm test
pnpm build                       # web/dist を作る（wrangler はこれを配信する）
```

ローカルで画面ごと試す（偽の Clerk を使い、本物の Clerk・本番の D1 には触れない）:

```sh
node scripts/mock-clerk.mjs 9871 &                     # 偽の Clerk
npx wrangler dev --local --port 8787 &                 # API Worker（.dev.vars は上の API Worker の節）
cd web && VITE_MOCK_CLERK_URL=http://localhost:9871 pnpm dev   # http://localhost:5173
```

ローカルではログイン画面を経由せず、`user_member` として自動ログインします。Clerk の公開キーが未設定の開発サーバーでは、`VITE_MOCK_CLERK_URL` を省略しても `http://localhost:9871` の偽の Clerk を使います。`?mock_user=user_outsider` を付けて開くと、許可リストにないユーザーとして試せます。`VITE_MOCK_CLERK_URL` は開発サーバーでだけ有効で、本番のビルドには入りません。本番のビルドには `VITE_CLERK_PUBLISHABLE_KEY`（Clerk の公開キー）が必要です。

## コミット前のシークレット検査

キー・トークンを誤ってコミットしないよう、[gitleaks](https://github.com/gitleaks/gitleaks) をコミット前に動かします。clone したら一度だけ有効にしてください（CI の `secrets` ジョブでも全履歴を調べます）。

```sh
brew install gitleaks
git config core.hooksPath .githooks
```

誤検知は `.gitleaks.toml` の allowlist に足します。

## ドキュメント

仕様書は [docs/](docs/README.md) にあります（機能・権限・画面・API・データモデル・計算式・AI・運用・開発手順）。

版は `Cargo.toml` の `workspace.package.version` が元で、GitHub のタグ `v<version>` と一致させます（画面のフッターと `/api/status` に出ます）。

## 使い方

```sh
cargo test                                   # 単体テスト + オフライン通し試験
python3 scripts/verify_sql.py target/poc_offline.sql   # 出力SQLをSQLiteで検証

# 実データ（ネットワークとキーが必要。コマンド一覧は docs/13）
cargo run -p batch-cli -- sync-master --dry-run master.sql   # JPX の上場銘柄一覧 → 銘柄マスタ
cargo run -p batch-cli -- sync-edinet --dry-run edinet.sql --from 2026-06-22 --until 2026-06-26 --limit 5   # EDINET（D1 に触れない）
cargo run -p batch-cli -- migrate
```

GitHub Actions の `daily-batch` ワークフローが日次バッチです。平日 18:30 JST に GitHub の schedule から起動され、定期実行では休場日（土日祝・12/31〜1/3）をスキップします。同日も毎回最新データを取得し、手動実行は休場日も動きます（`gh workflow run daily-batch -f force=true`。銘柄コードを限定する入力はありません）。

### API Worker（ローカル）

```sh
cargo install worker-build --locked                       # 初回のみ
for file in migrations/*.sql; do                          # 空のローカル D1 に全マイグレーションを適用
  npx wrangler d1 execute maaun-stock-insight --local --file "$file" || break
done
npx wrangler d1 execute maaun-stock-insight --local --file target/poc_offline.sql   # テストデータ
npx wrangler dev --local                                   # http://localhost:8787
curl "http://localhost:8787/api/stocks?dividend_yield_min=0.03&sort=pbr&order=asc"
curl "http://localhost:8787/api/status"
```

`--local` はローカルの D1 だけを使い、本番には触れません。

すべての `/api/*` は Clerk のセッショントークン（`Authorization: Bearer`）が必要です。ローカルでは偽の Clerk（`scripts/mock-clerk.mjs`）で本物と同じ流れ（RS256 の署名検証・JWKS・ユーザー取得）を試せます。

```sh
cat > .dev.vars <<'VARS'
CLERK_ISSUER=http://localhost:9871
CLERK_API_URL=http://localhost:9871/v1
AUTHORIZED_PARTIES=http://localhost:5173
CLERK_SECRET_KEY=sk_test_local_mock
ADMIN_NOTIFY_EMAIL=admin@example.test
VARS
node scripts/mock-clerk.mjs 9871 &
npx wrangler dev --local
curl -H "Authorization: Bearer $(curl -s localhost:9871/token/user_member)" localhost:8787/api/me
```

使えるのは、Google アカウントで確認済みで、かつ Clerk の `public_metadata` に `{"stock_insight": true}` があるユーザーと、`ADMIN_NOTIFY_EMAIL` と同じアドレスの管理者だけです。Clerk への問い合わせ結果は `users` に保存し、1時間ごとに確認し直します。

| エンドポイント | 内容 |
| --- | --- |
| `GET /api/me` | ログイン中のユーザー（管理者かどうかを含む） |
| `GET /api/stocks` | スクリーニング一覧。種類・検索語・業種・市場・規模・判定フラグ・`<指標>_min` / `<指標>_max`・`sort`・`order`・`page`（50件ずつ）。指標と条件の一覧は [docs/10](docs/10_api.md) |
| `GET /api/stocks/:code` | 銘柄詳細（指標・業績・株価/利回り系列・会社概要・配当方針・REIT情報） |
| `GET /api/stocks/:code/edinet` | 有報・半期報告書（EDINET、最新1通ずつ）から拾った配当方針の手がかりと該当の文 |
| `GET/PUT/DELETE /api/portfolio*` | 本人のポートフォリオと取得日の設定 |
| `GET/POST /api/recommendations*` | AIレコメンド・履歴・成績・作り直し（管理者のみ） |
| `GET /api/reits/rankings` ほか | J-REIT の定量評価・順位・比較 |
| `GET/POST/PUT/DELETE /api/themes*` | 注目テーマの閲覧・管理（管理は管理者のみ） |
| `GET /api/status` | 直近のバッチの状態と最新の株価日付 |

全ルート・入力・応答の正本は [docs/10](docs/10_api.md) です。

## シークレット（キー名のみ）

| キー名 | 設定先 | 用途 |
| --- | --- | --- |
| `JQUANTS_API_KEY` | GitHub Actions Secrets | J-Quants API（株価・財務の取得） |
| `EDINET_API_KEY` | GitHub Actions Secrets | EDINET API v2（有報・半期報告書の文章と有報XBRL） |
| `CLOUDFLARE_ACCOUNT_ID` | GitHub Actions Secrets | D1 HTTP API の宛先 |
| `D1_DATABASE_ID` | GitHub Actions Secrets | 書き込み先の D1 |
| `CLOUDFLARE_API_TOKEN` | GitHub Actions Secrets | D1 編集・R2 操作・Workers AI（意味検索使用時は Vectorize も必要） |
| `CLOUDFLARE_DEPLOY_API_TOKEN` | GitHub Actions Secrets | `deploy-manual` 用。対象WorkerのEditor相当（`Workers Scripts Write` 以上）だけを持つデプロイ専用トークン |

D1・R2 などのリソースは wrangler コマンドで作成します（一覧は [docs/03](docs/03_system_architecture.md#配置とバインディング)）。シークレットは `gh secret set` / `wrangler secret put` で設定します（手順は [docs/06](docs/06_secrets_and_repository.md)）。

## 既知の制約

- 営業利益は各決算短信から当期・前期の2期分のみ。3期以上は蓄積済みの過去の開示から補う
- DOE は簡易版（1株配当 ÷ BPS）
- 利回りパーセンタイルは週次の利回りが52点以上ある場合のみ算出
- J-Quants の規約上データの配布は制限されるため、利用は許可済みユーザーに限定する

## 免責

情報提供のみを目的としており、投資助言ではありません。投資判断はご自身の責任で行ってください。
