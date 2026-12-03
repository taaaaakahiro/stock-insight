#!/usr/bin/env python3
"""株価の動きの指標（price_change_3m / drop_from_high_1y）が仕様どおり保存・絞り込み・表示できるかを検証する。ネットワークも本番データも使わない。
Usage: python3 scripts/test_price_change.py

Feature: 株価の動きの指標の保存とスクリーニングへの伝搬
  Scenario: CLIに登録されたマイグレーションで列が追加される
    Given batch-cli の MIGRATIONS に登録されたSQLだけを順に適用したデータベース
    When indicators_latest の定義を確認する
    Then price_change_3m 列と drop_from_high_1y 列（REAL）が存在する
  Scenario: バッチの保存SQLが列と値を一致させる
    Given adapter-batch の指標 upsert SQL
    When 列名一覧と upsert の更新列を確認する
    Then 2列が INSERT 列と ON CONFLICT 更新列の両方に含まれ、列数は38
  Scenario: 3か月前の同日以前でいちばん新しい終値と比べる
    Given domain の price_change_3m
    When 実装を確認する
    Then 価格日の3か月前（なければその月の最終日）以前の最新の終値を基準にし、なければ出さない
  Scenario: 1年の窓の最高終値からの下落率を出す
    Given domain の drop_from_high_1y
    When 実装を確認する
    Then 価格日の1年前の同日以降の最高終値で割り、履歴が足りなくてもある期間だけで出す
  Scenario: スクリーニングの metric 一覧に含まれる
    Given domain の Metric::key()
    When キー一覧を確認する
    Then price_change_3m と drop_from_high_1y が返り、絞り込み・並べ替えに使える
  Scenario: 一覧クエリとJSON応答に含まれる
    Given adapter-cf の LIST_COLUMNS と stock_json
    When 読み出す列と出力キーを確認する
    Then 両方に2指標が含まれる
  Scenario: 画面の指標一覧にもある
    Given web の filters.ts
    When MetricKey と METRICS を確認する
    Then 両方に2指標が含まれ、絞り込み欄の「価格の動き」まとまりに入る
"""
import re
import sqlite3
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
COLS = ["price_change_3m", "drop_from_high_1y"]


def flatten(source):
    # Rust の文字列リテラル内のバックスラッシュ改行継続をつなぐ
    return source.replace("\\\n", "")


def registered_migrations():
    # batch-cli の migrate が適用するのは MIGRATIONS に登録されたSQLだけ
    src = (ROOT / "crates/batch-cli/src/main.rs").read_text()
    return re.findall(r'include_str!\("../../../migrations/([^"]+)"\)', src)


class PriceChangeMetrics(unittest.TestCase):
    def test_cli_migrations_add_the_columns(self):
        db = sqlite3.connect(":memory:")
        for name in registered_migrations():
            db.executescript((ROOT / "migrations" / name).read_text())
        cols = db.execute(
            "SELECT name, type FROM pragma_table_info('indicators_latest')"
        ).fetchall()
        for c in COLS:
            self.assertIn((c, "REAL"), cols)

    def test_batch_sql_writes_and_updates_the_columns(self):
        src = flatten((ROOT / "crates/adapter-batch/src/sql.rs").read_text())
        literals = re.findall(r'"((?:[^"\\]|\\.)*)"', src, re.S)
        columns = next(s for s in literals if s.startswith("code, run_id, fetched_at"))
        upsert = next(s for s in literals if s.startswith("ON CONFLICT(code) DO UPDATE"))
        names = [c.strip() for c in columns.split(",")]
        for c in COLS:
            self.assertIn(c, names)
            self.assertIn(f"{c} = excluded.{c}", upsert)
        # 列数と multi_row の分割基数が一致していること
        self.assertEqual(len(names), 38)

    def test_price_change_compares_with_close_3_months_ago(self):
        src = (ROOT / "crates/domain/src/indicators.rs").read_text()
        m = re.search(r"pub fn price_change_3m.*?\n}", src, re.S)
        self.assertIsNotNone(m)
        body = m.group(0)
        self.assertIn("months_ago(last.date, 3)", body)
        self.assertIn(".rev()", body, "新しい順に探して「以前でいちばん新しい」終値を取る")
        self.assertIn("last.close / base.close - 1.0", body)

    def test_drop_from_high_uses_max_close_in_1y_window(self):
        src = (ROOT / "crates/domain/src/indicators.rs").read_text()
        m = re.search(r"pub fn drop_from_high_1y.*?\n}", src, re.S)
        self.assertIsNotNone(m)
        body = m.group(0)
        self.assertIn("months_ago(last.date, 12)", body)
        self.assertIn("f64::max", body, "窓内の最高終値を取る")
        self.assertIn("1.0 - last.close / high", body)

    def test_metrics_are_screening_keys(self):
        src = (ROOT / "crates/domain/src/screening.rs").read_text()
        key_block = src.split("pub fn key(self)")[1].split("pub fn is_reit")[0]
        for c in COLS:
            self.assertIn(f'"{c}"', key_block)
        self.assertIn("[Metric; 25]", src)

    def test_list_query_and_json_response_include_the_columns(self):
        query = flatten((ROOT / "crates/adapter-cf/src/query.rs").read_text())
        json_src = (ROOT / "crates/adapter-cf/src/stock_json.rs").read_text()
        for c in COLS:
            self.assertIn(f"i.{c}", query)
            self.assertIn(f'"{c}"', json_src)

    def test_web_filter_lists_the_metrics(self):
        src = (ROOT / "web/src/lib/filters.ts").read_text()
        for c in COLS:
            self.assertIn(f'"{c}"', src)
        group = re.search(r'key: "price_move"[^}]*keys: \[([^\]]+)\]', src)
        self.assertIsNotNone(group)
        for c in COLS:
            self.assertIn(f'"{c}"', group.group(1))


if __name__ == "__main__":
    unittest.main()
