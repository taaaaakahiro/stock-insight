# 10 API仕様

実装元は [api-worker/src/lib.rs](../crates/api-worker/src/lib.rs)。全ルートでBearer JWTと利用許可が必要。管理権限は[権限仕様](user-permissions.md)、キャッシュは[共通処理](05_detailed_design.md)に従う。正常な変更応答もHTTP 200を返す。

## エンドポイント

| メソッド・パス | 入力 | 正常応答の構造 | 個別のエラー |
|---|---|---|---|
| `GET /api/me` | なし | `id, email, display_name, is_admin, role, permissions` | — |
| `GET /api/stocks` | 下記クエリ | `rows, total, page, page_size` | 不正条件400 |
| `GET /api/stocks/:code` | 銘柄コード | `stock, annual, quarters, yield_series, price_series, latest_disclosed, company_profile` | 不正コード400、指標なし404 |
| `GET /api/stocks/:code/edinet` | 銘柄コード | `code, docs`（未取得は空配列） | 不正コード400 |
| `GET /api/stocks/:code/reit` | 銘柄コード | REIT要約・詳細・履歴 | 不正コード400、未取得404 |
| `GET /api/stocks/:code/reit-assessment` | 銘柄コード | REIT分析の公開版と `items` | 不正コード400、未生成・対象なしは空配列 |
| `GET /api/reits/rankings` | `profile`, `sector`, `as_of` と任意の閾値 | J-REITの定量順位・暫定評価 | 条件不正400 |
| `GET /api/reits/:ticker/score` | 証券コード、任意で `as_of` または `run_id` | 1銘柄の定量評価と根拠 | 不正400、対象・指定版なし404 |
| `GET /api/reits/compare` | カンマ区切りの `tickers`、任意で `as_of` または `run_id` | 同じ公開版の最大5銘柄の定量評価 | 不正・重複・6件以上400、対象・指定版なし404 |
| `GET /api/reit/sectors` | なし | REIT分析の公開版とセクター別 `items` | 未生成は空配列 |
| `GET /api/status` | なし | `version, latest_run`（未実行はnull） | — |
| `GET /api/portfolio` | なし | `codes, rows` | — |
| `PUT /api/portfolio/:code` | 銘柄コード、本文不要 | `ok: true` | 不正コード400、上限409 `too_many` |
| `POST /api/portfolio/:code/acquisition` | `acquisition_date`: YYYY-MM-DDまたはnull | `ok: true` | 不正コード・日付・未来日400 |
| `DELETE /api/portfolio/:code` | 銘柄コード、本文不要 | `ok: true` | 不正コード400 |
| `GET /api/recommendations` | なし | `day`（未生成はnull） | — |
| `GET /api/recommendations/history` | 任意のbefore（正の安全整数） | runs（最大20件）, next_before | 不正cursorは400 |
| `GET /api/recommendations/history/:id` | 正の安全整数ID | run, candidates（当時のstock）, outcomes | 不正ID400、未公開・存在なし404 |
| `GET /api/recommendations/comparison` | なし | report（未評価はnull）, as_of, evaluated_at, version | — |
| `POST /api/recommendations/regenerate` | 本文不要、管理者のみ | `date, picks, dropped` | 前提不成立409 `skipped` |
| `GET /api/themes` | なし | `themes` | — |
| `GET /api/themes/:id` | 整数ID | `theme, stocks` | 不正ID400、存在しない404 |
| `POST /api/themes` | `name, words`、管理者のみ | `id` | 不正入力400、重複409 |
| `PUT /api/themes/:id` | 整数IDと `name, words`、管理者のみ | `ok: true` | 不正入力400、存在しない404、重複409 |
| `DELETE /api/themes/:id` | 整数ID、管理者のみ | `ok: true` | 不正ID400、存在しない404 |

`permissions` は `manage_themes` と `regenerate_recommendations` の真偽値。`role` は `superuser` / `general`。`is_admin` は互換用。

共通エラーは `{"error":{"code":"...","message":"..."}}`。未認証・不正トークン401、利用未許可・管理権限なし403、認証設定不足・情報取得不能503、内部処理失敗500。認証は未知のAPIの404判定より先に行う。エラー応答は `no-store`。

## スクリーニングのクエリ

[screening.rs](../crates/domain/src/screening.rs)が入力検証の正本。

| キー | 形式・既定値 |
|---|---|
| `kind` | `stock`（既定）/ `reit` / `etf` |
| `q` | コードの前方一致、名称の部分一致。前後空白除去・全角英数字の半角化、最大50文字 |
| `sector` | カンマ区切り、最大40件、各30文字以内 |
| `market` | 市場名のカンマ区切り（プライム・スタンダード・グロース） |
| `size` | `large,mid,small,none` の組み合わせ |
| `reit_sector` | `office,logistics,residential,hotel,retail,healthcare,diversified,infra` の組み合わせ |
| `valuation` | `cheap` / `neutral` / `expensive` |
| `no_loss_years`, `profit_uptrend`, `is_value`, `dividend_every_year`, `no_quarterly_loss`, `dividend_policy` | `1` / `true` / `0` / `false` |
| `<metric>_min`, `<metric>_max` | 有限の数値。両端を含む。下限≤上限 |
| `sort` | `code` または下記metric。既定 `dividend_yield` |
| `order` | `asc` / `desc`。既定 `desc` |
| `page` | 1〜1000、既定1。ページサイズは50固定 |

metricは25種類:

`price`, `dividend_ttm`, `dividend_yield`, `yield_percentile`, `pbr`, `per`, `payout_ratio`, `doe`, `consecutive_increases`, `operating_margin`, `sales_growth`, `op_growth`, `floating_ratio`, `unknown_ratio`, `reprice_ratio`, `reprice_max_ratio`, `avg_rate`, `occupancy`, `nav_multiple`, `doe_floor`, `doe_margin`, `op_growth_q`, `op_growth_ttm`, `price_change_3m`, `drop_from_high_1y`。

`dividend_ttm` は検索キーで、応答では採用配当を `dividend` として返す。条件間はAND、同一分類の複数選択はOR。NULLは数値範囲に一致せず、並べ替えでは末尾、同順位はコード昇順。未定義のクエリキーに独自の効果を期待しない。

業績が悪くないのに売られすぎた大型株は、`size=large` に下落の条件と業績の条件を組み合わせて探す。例: `drop_from_high_1y_min=0.2`（1年高値から20%以上下落）か `price_change_3m_max=-0.1`（3か月で10%以上下落）に、`op_growth_q_min=0`（直近四半期が営業増益）や `no_quarterly_loss=1`（四半期赤字なし）を足し、`sort=drop_from_high_1y&order=desc` で並べる。

J-REIT の `dividend` は1口当たりの年額（12か月分の会社予想を合計し、そろわなければ確定実績12か月分）。`dividend_basis` で予想（`forecast`）と実績（`actual`）を区別する。

## 応答の主要型

銘柄行は以下を持つ。不明値はnull、金額は円、比率は小数（0.035 = 3.5%）。PBR・PERは倍。日付は `YYYY-MM-DD`、Unix時刻の列は秒。

| グループ | フィールド |
|---|---|
| 銘柄 | `code, name, kind, market, sector33, size_class` |
| 株価・配当 | `price, price_date, dividend, dividend_basis, dividend_yield, yield_percentile, price_change_3m, drop_from_high_1y` |
| 指標 | `pbr, per, payout_ratio, doe, consecutive_increases, operating_margin, sales_growth, op_growth` |
| 判定 | `no_loss_years, profit_uptrend, valuation, dividend_every_year, no_quarterly_loss, is_value, dividend_cut` |
| 方針 | `progressive_dividend, no_dividend_cut, doe_floor, doe_goal, doe_forecast, payout_floor, payout_goal, payout_forecast, policy_gap` |
| 直近業績 | `op_growth_q, net_growth_q, op_growth_ttm, profit_one_off` |
| その他 | `fetched_at, data_years, reit` |

`policy_gap` は `basis, policy, now, upside`。`reit` は `sector, period_end, floating_ratio, unknown_ratio, reprice_ratio, reprice_max_ratio, avg_rate, occupancy`。計算式は[指標仕様](08_indicator_sources.md)。

- 銘柄詳細: `stock` は銘柄行。`annual` は新しい順で最大5期の財務と配当性向・営業利益率。`quarters` は古い順で最大20四半期の単独業績と前年同期比。系列は古い順の `[date, value]` 配列。`latest_disclosed` は数字のある最新本決算の開示日。`company_profile` は株式だけに返す最新有報の会社概要で、対象外・有報未取得ではnull。構造は `source`（書類ID・提出日・期末）、`business_text`、`shareholder_benefit`（`status` と `text`）、`segments`（`scope`、`revenue_basis`、`rows`、`unavailable_reason`）。未抽出の部分はnull。売上構成の金額は円、構成比は小数、欠損はnull。詳細は[会社概要仕様](21_company_profile.md)。
- EDINET: `docs` の各要素に書類種類・ID・提出日・期末、配当方針フラグ、下限・目標・根拠文、`phrases` を返す。
- REIT詳細: `code, doc_id, submitted, period_end, sector, balance, rate_mix, swap_notional, avg_rate, avg_years, reprice_1y, reprice_1y_max, property_count, leasable_m2, leased_m2, occupancy, checks, detail, history`。**このAPIの平均利率・稼働率は%値**であり、銘柄行の小数比率とは異なる。面積は㎡、金額は円。[REIT仕様](09_reit_debt.md)を参照。
- status: `latest_run` は `run_id, started_at, finished_at, status, latest_price_date, latest_fin_date`。
- ポートフォリオ: `codes` は登録コード、`rows` は銘柄行に `signals, reference_signals, acquisition_date, acquisition_price, acquisition_price_date` を追加した配列。
- レコメンド: `day` は `date, model, created_at, manual, rows`。行は銘柄行に `rank, grade, reason, themes` を追加。gradeは旧保存データではnullになりうる。`manual` は手動生成かどうか。
- テーマ: `id, name, words, count, updated_at`。詳細の `stocks` は `code, name, matched_word`（名称はnull可）。

テーマ入力の `words` は文字列配列またはカンマ・読点・改行区切りの文字列。配列の文字列以外の要素は除かれる。正規化・上限・再照合の仕様は[AI・テーマ](12_recommendations_and_themes.md)を参照。

推薦履歴の3APIは利用許可済みユーザー向け、Cache-Controlはno-store。履歴はpublishedとlegacy_incompleteのみ。入力・応答全文や失敗詳細は返さない。成績は完了バッチの最新結果のみ。価格収益率は小数、horizonは営業日数（0は最新）。状態・集計の意味は[成績仕様](16_recommendation_evaluation.md)を参照。

## REIT分析の応答

2つの分析APIは `private, no-store`。`status` は `ready` / `not_generated`、`update_status` は `not_started` / `running` / `ready` / `failed`、`attempted_at` は更新試行時刻。公開版がある場合は `run_id, generated_at, price_date, items` を返す。`generated_at` はrunの入力基準時刻で、処理終了時刻ではない。

銘柄の `items` は最大1件で `assessment, axis_assessments, quantitative, evidence, verified_metrics, document_issue` を含む。`assessment.axes` には固定判定の状態・理由・根拠ID・軸スコア・入力充足率を保持する。`axis_assessments` は軸ごとの状態・軸スコア・入力充足率・対象指標（キー・表示名・値・パーセンタイル・採用状態・出典参照）・該当した確認条件・不足指標を保持する。`quantitative` は `status, run_id, as_of_date, price_date` を保持し、出典再確認がない場合は `total_score, coverage_pct, rank_eligible` も保持する。出典再確認中の指標がある場合は `audit_hold=true` とし、総合点・全体充足率・順位対象判定は返さない。公開済みスナップショットがない場合は `status=missing` と理由だけを保持する。セクターの `items` は `sector, members, periods, ai_summary` を含む。期間の値は `sessions, return, direction, count, available, up_share, series, missing_codes`。欠損の騰落率はnull。定義は[REIT分析](17_reit_analysis.md)。

### J-REIT定量評価

`profile=total|distribution|profitability|finance|nav|valuation`（既定は `total`）。`sector` は用途コード、`min_yield` は確定12か月利回りの下限、`max_floating_ratio`・`max_ltv` は上限（各比率は小数）、`min_coverage` は充足率下限（0〜100）。閾値を指定した指標が欠損の場合は除外する。正式順位は `rank`、`sector_rank`、参考順位は `reference_rank`、`reference_sector_rank`。暫定評価の正式順位は `null` だが、暫定理由が低充足率だけで充足率20%以上なら参考順位を返す。価格・確定分配・財務開示の欠損または古さがある銘柄と、充足率20%未満の銘柄の参考順位は `null`。並びは銘柄ごとに参考順位を優先し、参考順位がなければ正式順位を使い、どちらもない銘柄を後ろにする。日付指定時は `as_of` 以下で最新の公開版を返す。

応答は `status`、`run`、`items`。未公開は `not_generated` と空配列。ランキングの `items` は順位と要約。詳細・比較の `items` は `summary` と `detail`（カテゴリ・指標内訳・数値と出典・履歴）を持つ。要約には株価 `price`（円/口、未取得はnull）と価格基準日 `price_date` を含める。比較の出力順は指定順。明示的に `run_id` を指定すると該当の公開版に固定する。Clerk認証が必要。キャッシュは `private, no-store`。[評価・データ仕様](20_reit_scoring.md)。
