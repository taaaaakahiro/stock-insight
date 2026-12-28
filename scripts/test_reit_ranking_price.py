#!/usr/bin/env python3
"""fixtures/reit_ranking_price.feature のシナリオを検証する。"""
import json
import re
import sqlite3
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
failures = []


def check(name, ok, detail=""):
    if not ok:
        failures.append(f"{name}: {detail}")


def rankings_sql():
    rust = (ROOT / "crates/adapter-cf/src/d1_reit_scoring.rs").read_text()
    match = re.search(r'const RANKINGS_SQL: &str = "([^"]+)";', rust)
    if not match:
        raise AssertionError("RANKINGS_SQL が見つかりません")
    return match.group(1)


class ReitRankingPriceTests(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(":memory:")
        self.db.execute("PRAGMA foreign_keys=ON")
        for path in sorted((ROOT / "migrations").glob("*.sql")):
            self.db.executescript(path.read_text())
        self.db.execute(
            "INSERT INTO reit_scoring_runs VALUES"
            " ('run','2026-11-08','jreit-v1',2,'JPX',1,'ready','fixture')"
        )

    def insert_score(self, ticker, price):
        summary = {
            "ticker": ticker,
            "name": "テスト投資法人",
            "sector": "office",
            "price_date": "2026-11-06",
            "total_score": 50.0,
            "coverage_pct": 80,
            "rank_eligible": True,
            "risks": [],
            "positives": [],
            "weaknesses": [],
        }
        detail = {"values": {}}
        if price is not None:
            detail["values"]["price"] = {"value": price, "valid": True, "sources": []}
        self.db.execute(
            "INSERT INTO reit_scores VALUES(?,?,?,?,?,?,?,?,?)",
            (
                "run",
                ticker,
                50.0,
                80,
                1,
                "[]",
                "{}",
                json.dumps(summary),
                json.dumps(detail),
            ),
        )

    def test_existing_snapshot_detail_supplies_ranking_price(self):
        self.insert_score("8951", 100000.0)
        self.insert_score("8952", None)
        rows = self.db.execute(rankings_sql(), ("run",)).fetchall()
        self.assertEqual([json.loads(r[0])["ticker"] for r in rows], ["8951", "8952"])
        self.assertEqual([r[1] for r in rows], [100000.0, None])


# Scenario: 価格時点列ではなく株価を表示する
ranking = (ROOT / "web/src/components/reit-ranking.tsx").read_text()
check("ランキング表に株価列", '"株価"' in ranking, "株価の見出しがない")
check("独立した価格時点列はない", '"価格時点"' not in ranking, "価格時点の見出しが残っている")
check(
    "株価は円/口で表示",
    'metricNumber(r.price, "JPY/unit")' in ranking,
    "r.price を JPY/unit で表示していない",
)
check(
    "価格基準日はランキング表に出さない",
    "r.price_date" not in ranking,
    "price_date の表示が残っている",
)
types = (ROOT / "web/src/lib/reit-scores.ts").read_text()
check("画面型に株価", "price: number | null;" in types, "ReitSummary.price がない")

# Scenario: 既存スナップショットからも株価を返す
sql = rankings_sql()
check(
    "一覧SQLはdetail内の株価だけを取り出す",
    "json_extract(detail_json,'$.values.price.value') AS price" in sql,
    "values.price.value を抽出していない",
)
check(
    "一覧SQLはdetail_json全文を返さない",
    not re.search(r"SELECT\s+summary_json\s*,\s*detail_json", sql, re.I),
    "detail_json 全文を選択している",
)
adapter = (ROOT / "crates/adapter-cf/src/d1_reit_scoring.rs").read_text()
check(
    "応答要約へpriceを入れる",
    'put_price(&mut item, json!(row.price));' in adapter
        and 'put_price(&mut summary, detail["values"]["price"]["value"].clone());' in adapter,
    "summary へ price を追加していない",
)
fixture = (ROOT / "fixtures/reit_ranking_price.feature").read_text()
for phrase in ("価格時点列ではなく株価を表示する", "既存スナップショットからも株価を返す"):
    check("Gherkinシナリオ", phrase in fixture, f"{phrase} がない")

if failures:
    for failure in failures:
        print(f"FAIL: {failure}")
    sys.exit(1)

if __name__ == "__main__":
    unittest.main()
