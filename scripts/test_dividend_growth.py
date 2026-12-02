#!/usr/bin/env python3
"""年平均増配率（dividend_growth）の列が仕様どおり保存・読み出しできるかを SQLite で検証する。ネットワークも本番データも使わない。
Usage: python3 scripts/test_dividend_growth.py

Feature: 年平均増配率の保存とレコメンド候補への伝搬
  Scenario: マイグレーションで列が追加される
    Given すべてのマイグレーションを順に適用したデータベース
    When indicators_latest の定義を確認する
    Then dividend_growth 列（REAL）が存在する
  Scenario: バッチの保存SQLが列と値を一致させる
    Given adapter-batch の指標 upsert SQL
    When 列名一覧と upsert の更新列を確認する
    Then dividend_growth が INSERT 列と ON CONFLICT 更新列の両方に含まれる
  Scenario: レコメンド候補の読み出しに増配率が含まれる
    Given adapter-cf の一覧列（LIST_COLUMNS）
    When 候補クエリの列を確認する
    Then i.dividend_growth が含まれる
"""
import re
import sqlite3
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def flatten(source):
    # Rust の文字列リテラル内のバックスラッシュ改行継続をつなぐ
    return source.replace("\\\n", "")


class DividendGrowth(unittest.TestCase):
    def test_migration_adds_the_column(self):
        db = sqlite3.connect(":memory:")
        for path in sorted((ROOT / "migrations").glob("*.sql")):
            db.executescript(path.read_text())
        cols = db.execute(
            "SELECT name, type FROM pragma_table_info('indicators_latest')"
        ).fetchall()
        self.assertIn(("dividend_growth", "REAL"), cols)

    def test_batch_sql_writes_and_updates_the_column(self):
        src = flatten((ROOT / "crates/adapter-batch/src/sql.rs").read_text())
        literals = re.findall(r'"((?:[^"\\]|\\.)*)"', src, re.S)
        columns = next(s for s in literals if s.startswith("code, run_id, fetched_at"))
        self.assertIn("dividend_growth", columns.split(", "))
        upsert = next(s for s in literals if s.startswith("ON CONFLICT(code) DO UPDATE"))
        self.assertIn("dividend_growth = excluded.dividend_growth", upsert)
        # 列数と multi_row の分割基数（36列）が一致していること
        self.assertEqual(len(columns.split(", ")), 36)

    def test_candidate_query_reads_the_column(self):
        src = flatten((ROOT / "crates/adapter-cf/src/query.rs").read_text())
        self.assertIn("i.dividend_growth", src)
        # ソートキーに増配率があること（増配余地の後）
        domain = (ROOT / "crates/domain/src/recommend.rs").read_text()
        upside = domain.index("policy_upside\n                    .unwrap_or(0.0)")
        growth = domain.index("dividend_growth\n                    .unwrap_or(0.0)")
        score = domain.index(".then_with(|| b.score().cmp(&a.score()))")
        self.assertLess(upside, growth)
        self.assertLess(growth, score)


if __name__ == "__main__":
    unittest.main()
