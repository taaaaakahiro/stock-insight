#!/usr/bin/env python3
"""年平均増配率（dividend_growth）の列が仕様どおり保存・読み出しできるかを SQLite で検証する。ネットワークも本番データも使わない。
Usage: python3 scripts/test_dividend_growth.py

Feature: 年平均増配率の保存とレコメンド候補への伝搬
  Scenario: CLIに登録されたマイグレーションで列が追加される
    Given batch-cli の MIGRATIONS に登録されたSQLだけを順に適用したデータベース
    When indicators_latest の定義を確認する
    Then dividend_growth 列（REAL）が存在する
  Scenario: migrations 配下のSQLはすべて MIGRATIONS に登録される
    Given migrations ディレクトリの *.sql 一覧
    When batch-cli の MIGRATIONS 登録名を確認する
    Then すべてのファイルが登録されている
  Scenario: バッチの保存SQLが列と値を一致させる
    Given adapter-batch の指標 upsert SQL
    When 列名一覧と upsert の更新列を確認する
    Then dividend_growth が INSERT 列と ON CONFLICT 更新列の両方に含まれる
  Scenario: 年平均増配率は期末日の実経過年数で計算する
    Given domain の dividend_cagr
    When シグネチャと計算を確認する
    Then （期末日, DPS）のペアを受け取り期末日の差を経過年数に使う
  Scenario: 半期決算のREITでは年平均増配率を計算しない
    Given domain の compute
    When reit_distributions がある入力を確認する
    Then dividend_growth は None になる
  Scenario: レコメンド候補の読み出しに増配率が含まれる
    Given adapter-cf の一覧列（LIST_COLUMNS）
    When 候補クエリの列を確認する
    Then i.dividend_growth が含まれる
  Scenario: 推奨・強く推奨には年平均増配率が必要
    Given domain の3段階評価（grade）
    When strong と recommend の条件を確認する
    Then 両方に増配率の下限があり、実績不明や5%未満は注目どまりになる
"""
import re
import sqlite3
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def flatten(source):
    # Rust の文字列リテラル内のバックスラッシュ改行継続をつなぐ
    return source.replace("\\\n", "")


def registered_migrations():
    # batch-cli の migrate が適用するのは MIGRATIONS に登録されたSQLだけ
    src = (ROOT / "crates/batch-cli/src/main.rs").read_text()
    return re.findall(r'include_str!\("../../../migrations/([^"]+)"\)', src)


class DividendGrowth(unittest.TestCase):
    def test_cli_migrations_add_the_column(self):
        db = sqlite3.connect(":memory:")
        for name in registered_migrations():
            db.executescript((ROOT / "migrations" / name).read_text())
        cols = db.execute(
            "SELECT name, type FROM pragma_table_info('indicators_latest')"
        ).fetchall()
        self.assertIn(("dividend_growth", "REAL"), cols)

    def test_all_migration_files_are_registered(self):
        files = {p.name for p in (ROOT / "migrations").glob("*.sql")}
        registered = set(registered_migrations())
        self.assertEqual(files - registered, set(), "MIGRATIONS 未登録のSQLがある")

    def test_batch_sql_writes_and_updates_the_column(self):
        src = flatten((ROOT / "crates/adapter-batch/src/sql.rs").read_text())
        literals = re.findall(r'"((?:[^"\\]|\\.)*)"', src, re.S)
        columns = next(s for s in literals if s.startswith("code, run_id, fetched_at"))
        names = [c.strip() for c in columns.split(",")]
        self.assertIn("dividend_growth", names)
        upsert = next(s for s in literals if s.startswith("ON CONFLICT(code) DO UPDATE"))
        self.assertIn("dividend_growth = excluded.dividend_growth", upsert)
        # 列数と multi_row の分割基数（38列）が一致していること
        self.assertEqual(len(names), 38)

    def test_cagr_uses_period_end_dates(self):
        src = (ROOT / "crates/domain/src/indicators.rs").read_text()
        m = re.search(r"pub fn dividend_cagr.*?\n}", src, re.S)
        self.assertIsNotNone(m)
        self.assertIn("newest_first: &[(Date, f64)]", m.group(0))
        self.assertIn("to_days()", m.group(0))

    def test_reit_has_no_annual_dividend_growth(self):
        src = (ROOT / "crates/domain/src/indicators.rs").read_text()
        i = src.index("dividend_growth: market")
        self.assertIn("reit_distributions", src[i : i + 400])
        self.assertIn("is_none()", src[i : i + 400])

    def test_candidate_query_reads_the_column(self):
        src = flatten((ROOT / "crates/adapter-cf/src/query.rs").read_text())
        self.assertIn("i.dividend_growth", src)
        # ソートキーで増配率が財務加点の前にあること（同じ評価内では増配率が先に効く）
        domain = (ROOT / "crates/domain/src/recommend.rs").read_text()
        growth = domain.index("dividend_growth\n                    .unwrap_or(0.0)")
        quality = domain.index("b.quality_score.cmp(&a.quality_score)")
        upside = domain.index("policy_upside\n                    .unwrap_or(0.0)")
        score = domain.index(".then_with(|| b.score().cmp(&a.score()))")
        self.assertLess(growth, quality)
        self.assertLess(quality, upside)
        self.assertLess(upside, score)

    def test_growth_is_required_for_recommend_and_strong(self):
        src = (ROOT / "crates/domain/src/recommend.rs").read_text()
        self.assertIn("RECOMMEND_GROWTH_MIN: f64 = 0.05", src)
        # 推奨・強く推奨の両方に増配率の条件がある
        grade = re.search(r"pub fn grade\(.*?\n    \}", src, re.S)
        self.assertIsNotNone(grade)
        self.assertEqual(grade.group(0).count("grows_enough()"), 2)
        # 下限の判定は年平均増配率（不明なら不成立）
        gate = re.search(r"pub fn grows_enough.*?\n    \}", src, re.S)
        self.assertIsNotNone(gate)
        self.assertIn("dividend_growth", gate.group(0))
        self.assertIn("RECOMMEND_GROWTH_MIN", gate.group(0))


if __name__ == "__main__":
    unittest.main()
