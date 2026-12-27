#!/usr/bin/env python3
"""fixtures/portfolio_signal_badge.feature のシナリオを、画面コードの構造で検証する。

React の描画結果を実行せず、シナリオが要求する構造（タブのバッジ、件数の数え方、
取り直しの合図、失敗時の扱い）がソースに存在することを確認する。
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


lib = read("lib/portfolio.tsx")
app = read("App.tsx")

# Scenario: 件数はポートフォリオの取得で更新し専用APIは使わない
check(
    "件数は rows の主サインから数える",
    re.search(r"rows\.filter\(\(h\)\s*=>\s*h\.signals\.length\s*>\s*0\)\.length", lib),
    "rows.filter((h) => h.signals.length > 0).length がない",
)
check(
    "バッジ専用のAPIを呼ばない",
    lib.count('"/api/portfolio"') >= 1 and not re.search(r'"/api/portfolio/[^"]*"', lib.replace("${encodeURIComponent(code)}", "")),
    "portfolio 以外の取得パスがある",
)
check(
    "登録・解除のたびに取り直す",
    re.search(r"if \(version > 0\) load\(\);", lib),
    "version による取り直しがない",
)
check(
    "件数は state として共有する",
    "signaledCount" in lib and "setSignaledCount" in lib,
    "signaledCount がコンテキストにない",
)

# Scenario: 取得に失敗したときはバッジを出さない
check(
    "失敗時は件数を null に戻す",
    re.search(r"catch\(.*?\)\s*=>\s*\{[^}]*setSignaledCount\(null\)", lib, re.S),
    "catch で setSignaledCount(null) がない",
)

# Scenario: 主サインのある銘柄があればタブに件数のバッジを出す
trigger = re.search(r'<TabsTrigger value="portfolio">(.*?)</TabsTrigger>', app, re.S)
check("ポートフォリオのタブがある", trigger is not None, "TabsTrigger がない")
if trigger:
    body = trigger.group(1)
    check(
        "バッジは0件では出さない",
        "signaledCount != null && signaledCount > 0" in body,
        "signaledCount > 0 の条件がない",
    )
    check(
        "バッジに件数を出す",
        "{signaledCount}" in body,
        "件数の描画がない",
    )
    check(
        "バッジは赤系（expensive）で目立たせる",
        "rounded-full" in body and "expensive" in body,
        "丸い赤系のバッジでない",
    )
    check(
        "登録件数の表示は残す",
        "{codes.size}" in body,
        "従来の登録件数表示が消えている",
    )

# Scenario: 参考サインだけでは件数に入れない（主サインは signals、参考は reference_signals）
check(
    "参考サインを件数に混ぜない",
    "reference_signals" not in re.search(r"setSignaledCount\(.*?\);", lib, re.S).group(0)
    if re.search(r"setSignaledCount\(.*?\);", lib, re.S)
    else False,
    "件数の計算に reference_signals が入っている",
)

if failures:
    for f in failures:
        print(f"FAIL: {f}", file=sys.stderr)
    sys.exit(1)
print("portfolio signal badge OK")
