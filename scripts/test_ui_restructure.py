#!/usr/bin/env python3
"""fixtures/ui_reit_consolidation.feature のシナリオを、画面コードの構造で検証する。

React の描画結果を実行せず、シナリオが要求する構造（どの部品をどこで出すか、
管理者だけの分岐があるか）がソースに存在することを確認する。
"""
import re
import sys
from pathlib import Path

WEB = Path(__file__).resolve().parent.parent / "web" / "src"
failures = []


def check(name, ok, detail=""):
    if not ok:
        failures.append(f"{name}: {detail}")


def read(p):
    return (WEB / p).read_text()


# Scenario: J-REITランキングはスクリーニングのREIT種別に表示する
screening = read("pages/screening-page.tsx")
check(
    "REIT種別は一覧を取得しない",
    re.search(r'if \(filters\.kind === "reit"\) return;', screening)
    and screening.index('filters.kind === "reit"') < screening.index("apiGet<StockPage>"),
    "取得前の早期リターンがない",
)
check(
    "REIT種別はランキングを直接出す",
    "<ReitRanking />" in screening,
    "ReitRanking を描画していない",
)
check("案内コンポーネントは廃止", "ReitGateway" not in screening, "ReitGateway が残っている")

# Scenario: REITを開いても一覧の条件は保持する
check(
    "種類切替は条件を退避・復元する",
    "switchKindPreserving" in screening and "snapshots" in screening,
    "条件退避を使った種類切替がない",
)

# Scenario: ETFタブは価格・分配金のみと明記する
check(
    "ETFは価格・分配金のみの注記",
    'filters.kind === "etf"' in screening and "価格・分配金のみ" in screening,
    "ETF の注記がない",
)

# Scenario: セクター動向・共通部品・自動適用（スクリーニングのREITタブ）
ranking = read("components/reit-ranking.tsx")
check("ランキングにセクター動向", "<ReitSectors" in ranking, "ReitSectors がない")
check(
    "ランキングの絞り込みは共通部品",
    'from "@/components/filter-ui"' in ranking,
    "filter-ui を使っていない",
)
check(
    "ランキングは自動適用（送信ボタンなし）",
    'type="submit"' not in ranking and "e.preventDefault()" in ranking,
    "絞り込みに送信操作が残っている",
)

# Scenario: 銘柄詳細のREIT評価は3タブ
detail = read("pages/stock-detail-page.tsx")
for value in ('value="score"', 'value="debt"', 'value="assessment"'):
    check("REIT詳細の3タブ", value in detail, f"{value} がない")
check("定量評価が最初に開く", 'defaultValue="score"' in detail, "defaultValue が score でない")
check(
    "タブの役割を明記",
    "数字で比較" in detail and "固定した3軸判定" in detail,
    "点数比較用・固定判定確認用の説明がない",
)

# Scenario: 検証用の表示は管理者だけに出す
history = read("pages/recommend-history.tsx")
check("全候補表示は管理者のみ", "{isAdmin && (" in history, "isAdmin 分岐がない")
check(
    "旧データは管理者のみ",
    'r.status !== "legacy_incomplete"' in history,
    "legacy_incomplete の除外がない",
)
check(
    "成績比較レポートは管理者のみ",
    history.index("{isAdmin && (") < history.index("<RecommendComparison"),
    "RecommendComparison が isAdmin の外にある",
)

# Scenario: 注目テーマはAIレコメンド内に表示する
recommend = read("pages/recommend-page.tsx")
app = read("App.tsx")

# Scenario: 上位の画面タブにJ-REITランキングは表示しない / 旧URLの付け替え
check("上位タブにREITランキングがない", '"reits"' not in app, "View やタブに reits が残っている")
check(
    "Appはランキングを直接描画しない",
    "ReitRanking" not in app,
    "App に ReitRanking が残っている",
)
check(
    "旧 #reits は kind=reit に付け替える",
    'case "#reits":' in app and 'params.set("kind", "reit")' in app and 'setView("screening")' in app,
    "#reits から kind=reit への付け替えがない",
)
check("テーマはAIレコメンド内", "<ThemesPanel" in recommend, "ThemesPanel がない")
check("注目テーマのタブはない", '"themes"' not in app, "View やタブに themes が残っている")
check(
    "旧 #themes はAIレコメンドとして開く",
    'case "#themes":' in app and 'return "recommend"' in app,
    "#themes のリダイレクトがない",
)

if failures:
    for f in failures:
        print(f"FAIL: {f}")
    sys.exit(1)
print("ui restructure OK")
