#!/usr/bin/env python3
"""fixtures/reit_nav_units.feature のシナリオをコード構造で検証する。"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
failures = []


def check(name, ok, detail=""):
    if not ok:
        failures.append(f"{name}: {detail}")


def read(path):
    return (ROOT / path).read_text()


fixture = read("fixtures/reit_nav_units.feature")
for scenario in (
    "計算式符号つきの単位セルを発行済投資口数の単位として読む",
    "口数として確認できない単位は採用しない",
    "同じ期末に複数の異なる口数があるときは採用しない",
    "解析ルールの修正後に既存の欠損NAVを補完する",
):
    check("Gherkinシナリオ", f"Scenario: {scenario}" in fixture, scenario)

spec = read("docs/09_reit_debt.md")
scoring_spec = read("docs/20_reit_scoring.md")
check(
    "仕様は計算式符号つき単位を認める",
    "`(d) 口`" in spec and "符号が英字1文字の括弧付き" in spec,
    "発行済投資口数の単位ルールがない",
)
check(
    "仕様は確認できない単位を採用しない",
    "`千口` など口数以外の単位" in spec and "採用しない" in spec,
    "不採用ルールがない",
)
check(
    "定量評価仕様はREIT仕様の口数確認を参照する",
    "発行済投資口数は[REIT仕様]" in scoring_spec and "1口NAVを欠損とする" in scoring_spec,
    "定量評価側の参照がない",
)

code = read("crates/adapter-batch/src/reit_assets.rs")
check(
    "単位セル判定関数",
    "fn investment_unit_cell(cell: &str) -> bool" in code,
    "investment_unit_cell がない",
)
check(
    "従来の単位表記を維持する",
    'matches!(cell, "口" | "(口)")' in code,
    "口 / (口) の判定がない",
)
check(
    "計算式符号は英字1文字だけを認める",
    "symbol.chars().count() == 1" in code and "is_ascii_alphabetic" in code,
    "符号の境界条件がない",
)
check(
    "発行済投資口数の列で単位セル判定を使う",
    "labels.iter().any(|cell| investment_unit_cell(cell))" in code,
    "issued_units から判定が呼ばれていない",
)
regression = code.split("fn accepts_a_calculation_symbol_in_the_units_cell()", 1)
regression = regression[1].split("#[test]", 1)[0] if len(regression) == 2 else ""
check(
    "Gherkinに対応する Rust テスト",
    '"(d) 口", "（ｄ） 口"' in regression
    and '"(12) 口", "(ab) 口", "(千) 口", "千口", "(d) 千口"' in regression,
    "境界条件を含む回帰テストがない",
)
check(
    "NAV計算の回帰テスト",
    "assert_eq!(assets.nav_per_unit, Some(120.0));" in regression,
    "計算式符号つき単位で nav_per_unit を確認するテストがない",
)

# Scenario: 同じ期末に複数の異なる口数があるときは採用しない
check(
    "表をまたぐ口数の不一致を採用しない Rust テスト",
    "conflicting_issued_units_are_not_adopted_across_tables" in code,
    "口数不一致の回帰テストがない",
)
check(
    "発行済投資口数を表ごとに確定せず全体で照合する",
    "let mut values = vec![];" in code and "same_value(values.into_iter())" in code,
    "口数の全体照合がない",
)

# Scenario: 解析ルールの修正後に既存の欠損NAVを補完する
edinet = read("crates/adapter-batch/src/edinet.rs")
batch = read("crates/batch-cli/src/main.rs")
match = re.search(r"REIT_ASSETS_PARSE_VERSION: i64 = (\d+)", edinet)
check(
    "NAV解析版を引き上げる",
    match is not None and int(match.group(1)) >= 3,
    "REIT_ASSETS_PARSE_VERSION が3未満",
)
check(
    "明細JSONに解析版を保存する",
    '"assets_parse_version": REIT_ASSETS_PARSE_VERSION' in edinet,
    "assets_parse_version の保存がない",
)
check(
    "欠損NAVだけを補完対象にする",
    "json_extract(d.body, '$.assets.nav_per_unit') IS NULL" in batch
    and "COALESCE(json_extract(d.body, '$.assets_parse_version'), 0) < ?" in batch,
    "欠損NAVと旧解析版の条件がない",
)
check(
    "採用済みNAVは上書きしない",
    "AND json_extract(body, '$.assets.nav_per_unit') IS NULL" in batch,
    "UPDATEが採用済みNAVを除いていない",
)
check(
    "補完時に解析版を更新する",
    "'$.assets_parse_version', ?" in batch,
    "UPDATEで解析版を更新していない",
)

if failures:
    for failure in failures:
        print(f"FAIL: {failure}")
    sys.exit(1)
print("reit nav units OK")
