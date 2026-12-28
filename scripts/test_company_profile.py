#!/usr/bin/env python3
"""fixtures/company_profile.feature のシナリオを、画面・API・バッチの構造で検証する。

Reactアプリ全体やEDINETの外部APIは実行せず、シナリオが要求する状態区別・配置・
抽出の接続がソースに存在することを確認する。抽出ルール自体は cargo test が合成CSV/XBRLで検証する。
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
failures = []


def check(name, ok, detail=""):
    if not ok:
        failures.append(f"{name}: {detail}")


def read(p):
    return (ROOT / p).read_text()


feature = read("fixtures/company_profile.feature")
for scenario in [
    "事業内容と売上構成と株主優待を表示する",
    "企業説明を段落と事業名の区切りで表示する",
    "平坦化された株主優待を区切りが分かる行で表示する",
    "株主優待がないと明示されている",
    "単一セグメントでは売上構成表を出さない",
    "再抽出前は判定不能と区別する",
    "廃止済みの株主優待は過去の実績と区別する",
    "type1取得の失敗では保存済みの売上構成を消さない",
    "一部が欠けたその他は構成比の分母に入れない",
]:
    check(f"featureにシナリオ「{scenario}」がある", scenario in feature)

page = read("web/src/pages/stock-detail-page.tsx")
company_pos = page.find("<CompanyProfileCard")
dividend_pos = page.find("<DividendPolicy")
check(
    "会社概要は配当方針より前に置く",
    company_pos != -1 and dividend_pos != -1 and company_pos < dividend_pos,
    f"company={company_pos}, dividend={dividend_pos}",
)
check("会社概要は株式だけに出す", "{stock && (" in page[:dividend_pos], "stock 条件がない")

component = read("web/src/components/company-profile.tsx")
for text in [
    "企業説明",
    "売上構成",
    "株主優待",
    "BUSINESS_INITIAL_CHARS = 480",
    "businessDisplayLines",
    "benefitDisplayText",
    "BENEFIT_INITIAL_CHARS = 1200",
    "最新の有価証券報告書時点",
    "該当欄から判定できません",
]:
    # 文言の一部は変化しやすいので、判定不能文だけは実際の文言に合わせて後で個別確認する
    if text == "該当欄から判定できません":
        continue
    check(f"画面に「{text}」がある", text in component)
check("none は「なし」と表示する", 'benefit.status === "none"' in component and ">なし</p>" in component)
check("unknown と未取り込みを分ける", "株主優待をまだ取り込んでいません" in component and "特典欄から判定できません" in component)
for reason in ["not_tagged", "single_segment", "missing_labels", "unsupported_standard", "fetch_failed", "unreadable"]:
    check(f"売上構成の理由 {reason} がある", f"{reason}:" in component)
check("売上構成の表に構成比がある", "構成比" in component and "revenue_ratio" in component)

extractor = read("crates/adapter-batch/src/company_profile.rs")
check("株主優待はtype=1を優先する", "extract_shareholder_benefit_from_xbrl_zip" in extractor)
check("抽出版は2", "COMPANY_PROFILE_VERSION: i64 = 2" in extractor)

api_ts = read("web/src/lib/api.ts")
check("画面の型にcompany_profileがある", "company_profile: CompanyProfile | null" in api_ts)

api_rs = read("crates/api-worker/src/lib.rs")
check(
    "API応答にcompany_profileを載せる",
    '"company_profile": d.company_profile.as_ref().map(company_profile_json)' in api_rs,
)
for key in ["business_text", "shareholder_benefit", "segments", "unavailable_reason", "external_customers"]:
    check(f"API JSONに {key} がある", f'"{key}"' in api_rs)

usecase = read("crates/usecase/src/detail.rs")
check("株式以外は会社概要を読まない", 'if latest.kind == "stock"' in usecase, "kind 条件がない")
check("詳細モデルに出典を持つ", "CompanyProfileSource" in usecase and "period_end" in usecase)

batch = read("crates/batch-cli/src/main.rs")
check("有報の会社概要だけを抽出する", 'company_profile && doc.kind == domain::disclosure::DocKind::Annual' in batch)
check("type=1の失敗をfetch_failedとして保存する", "segments_fetch_failed" in batch)
check(
    "fetch_failedでは抽出版を進めない",
    'segments.unavailable_reason.as_deref() != Some("fetch_failed")' in batch,
)

extractor = read("crates/adapter-batch/src/company_profile.rs")
check("株主優待の特典欄を探す", "株主に対する特典" in extractor)
check("廃止済み優待を現行制度と区別する", "廃止いたしました" in extractor and "benefit_abolition_does_not_count_past_grants_as_current" in extractor)
check("欠けたその他を分母から外す検証がある", "incomplete_other_is_excluded_from_ratio_denominator" in extractor)
check("XBRLのセグメント軸を読む", "OperatingSegmentsAxis" in extractor)
check("会社独自メンバーの日本語ラベルを使う", "parse_label_linkbase" in extractor and 'lang").is_some_and(|l| l == "ja"' in extractor)

migration = read("migrations/0030_company_profile.sql")
for col in ["shareholder_benefit_status", "shareholder_benefit_text", "segments_json", "company_profile_version"]:
    check(f"マイグレーションに {col} がある", col in migration)
check(
    "batch-cli migrate が0030を適用する",
    'include_str!("../../../migrations/0030_company_profile.sql")' in batch,
)

sql = read("crates/adapter-batch/src/sql.rs")
check(
    "type=1失敗では保存済みsegments_jsonを残す",
    "segments_json = CASE" in sql and "edinet_docs.segments_json IS NOT NULL" in sql,
)

d1 = read("crates/adapter-batch/src/d1.rs")
check(
    "再取得は株式の有報に限定する",
    "edinet_docs_for_company_profile_refetch" in d1 and "s.kind = 'stock'" in d1 and "e.doc_kind = 'annual'" in d1,
)
check("fetch_failedを再取得対象に残す", "fetch_failed" in d1)

workflow = read(".github/workflows/daily-batch.yml")
check("workflow入力がある", "refetch_company_profile:" in workflow)
check("workflowがCLIフラグを渡す", "--refetch-company-profile" in workflow)

if failures:
    for f in failures:
        print(f"FAIL: {f}", file=sys.stderr)
    sys.exit(1)
print("company profile OK")
