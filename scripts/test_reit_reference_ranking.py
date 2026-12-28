#!/usr/bin/env python3
"""fixtures/reit_reference_ranking.feature のシナリオをコード構造で検証する。"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
failures = []


def check(name, ok, detail=""):
    if not ok:
        failures.append(f"{name}: {detail}")


def read(path):
    return (ROOT / path).read_text()


fixture = read("fixtures/reit_reference_ranking.feature")
for scenario in (
    "充足率が低いだけの銘柄は参考順位に含める",
    "価格や開示が古い銘柄は参考順位に含めない",
    "画面は参考順位を順位の列に表示する",
    "固定金利割合は確認分だけを分子にする",
):
    check("Gherkinシナリオ", f"Scenario: {scenario}" in fixture, scenario)

# Scenario: 充足率が低いだけの銘柄は参考順位に含める
scoring = read("crates/adapter-batch/src/reit_scoring.rs")
domain = read("crates/domain/src/reit_scoring.rs")
check("参考順位の下限は20%", "MIN_REFERENCE_COVERAGE: u32 = 20" in domain)
check(
    "低充足率だけを参考順位に含める",
    'reason == "low_coverage"' in scoring and "reference_eligible" in scoring,
    "low_coverage だけを許可する判定がない",
)
check(
    "正式順位と参考順位を別に保存する",
    '"reference_ranks"' in scoring and '"reference_sector_ranks"' in scoring,
    "reference_ranks / reference_sector_ranks がない",
)
check(
    "下限ちょうどの Rust テスト",
    "low_coverage_only_receives_a_reference_rank_but_no_formal_rank" in scoring,
    "coverage=20 のテストがない",
)

# Scenario: 価格や開示が古い銘柄は参考順位に含めない
check(
    "古い価格の Rust テスト",
    "stale_issuer_can_benchmark_but_receives_no_formal_or_reference_rank" in scoring,
    "stale price を参考順位から外すテストがない",
)

# Scenario: 画面は参考順位を順位の列に表示する
api = read("crates/api-worker/src/reit_scores.rs")
ranking = read("web/src/components/reit-ranking.tsx")
types = read("web/src/lib/reit-scores.ts")
check(
    "APIは参考順位を返す",
    'item["reference_rank"]' in api and 'item["reference_sector_rank"]' in api,
    "API応答に参考順位がない",
)
check(
    "APIは参考順位で並べる",
    'items.sort_by_key(|r| {\n        r["reference_ranks"][profile]' in api,
    "並び替えが参考順位優先でない",
)
check(
    "型に参考順位がある",
    "reference_rank: number | null" in types and "reference_sector_rank: number | null" in types,
    "RankedReit 型に参考順位がない",
)
check(
    "画面は参考順位を表示する",
    "全体 / 用途順位（参考）" in ranking
    and "r.reference_rank" in ranking
    and "r.reference_sector_rank" in ranking,
    "ランキング表が参考順位を使っていない",
)
check(
    "暫定的な比較の注記",
    "採点項目が銘柄ごとに異なることがある" in ranking,
    "参考順位の注意書きがない",
)

# Scenario: 固定金利割合は確認分だけを分子にする
debt = read("web/src/components/reit-debt.tsx")
debt_test = read("web/src/components/reit-debt.test.tsx")
check(
    "固定金利割合タイル",
    "固定金利の割合（確認分）" in debt and "confirmedFixedRatio(d.rate_mix)" in debt,
    "詳細画面に固定金利割合がない",
)
check(
    "分子は固定明記とスワップ固定だけ",
    "rateMix.fixed + rateMix.swap_fixed + rateMix.swap_amount_only" in debt
    and "rateMix.bonds" not in debt.split("const HATCH")[0].split("confirmedFixedRatio")[-1]
    and "rateMix.unknown" not in debt.split("const HATCH")[0].split("confirmedFixedRatio")[-1],
    "投資法人債または記載なしを分子に入れている",
)
check(
    "固定金利割合の単体テスト",
    "counts only fixed-rate amounts confirmed in the filing" in debt_test,
    "confirmedFixedRatio のテストがない",
)

if failures:
    for failure in failures:
        print(f"FAIL: {failure}")
    sys.exit(1)
print("reit reference ranking OK")
