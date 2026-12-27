#!/usr/bin/env python3
"""fixtures/recommendation_quality_floor.feature のシナリオを、仕様とコードの構造で検証する。

AIの母集団（ルール候補からAIに渡す上位20件）を、評価点（財務加点の合計、0-10）が
6以上の銘柄だけに絞る。6未満はAIに渡さず、公開レコメンドにもならない。6以上が
5件（MIN_PICKS）未満ならAIを呼ばず生成せず、旧公開版を維持する。
"""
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


feature = read("fixtures/recommendation_quality_floor.feature")
for scenario in [
    "評価点6の銘柄はAIの母集団に入る",
    "評価点5の銘柄はAIの母集団に入らない",
    "評価点6以上が5件未満なら生成しない",
    "過去の履歴は変更しない",
]:
    check(f"シナリオがある: {scenario}", scenario in feature)

domain = read("crates/domain/src/recommend.rs")
check(
    "下限は6",
    re.search(r"pub const MIN_AI_QUALITY_SCORE: u8 = 6;", domain) is not None,
    "MIN_AI_QUALITY_SCORE が6でない",
)

use_case = read("crates/usecase/src/recommend.rs")
check(
    "AIの母集団を絞る関数がある",
    re.search(r"fn filter_ai_pool\(candidates: &\[Candidate\]\)", use_case) is not None,
    "filter_ai_pool がない",
)
check(
    "生成時にAIの母集団へ適用する",
    re.search(
        r"let mut picks = filter_ai_pool\(&candidates_of\(&rows, &themes\)\);",
        use_case,
    )
    is not None,
    "build_and_save が filter_ai_pool を通っていない",
)
check(
    "6以上が5件未満ならAIを呼ぶ前に止める",
    re.search(
        r"if picks\.len\(\) < MIN_PICKS \{.*?MIN_AI_QUALITY_SCORE",
        use_case,
        re.S,
    )
    is not None,
    "6以上の件数チェックがない",
)
check(
    "AIに渡す前に20件へ切り詰める（絞った後の順位）",
    re.search(
        r"filter_ai_pool\(&candidates_of\(&rows, &themes\)\);.*?picks\.truncate\(RERANK_POOL\);",
        use_case,
        re.S,
    )
    is not None,
    "フィルタがAIへの入力より後になっている",
)
check(
    "ちょうど5件なら保存する境界テストがある",
    "fn saves_with_exactly_five_candidates_meeting_the_quality_floor" in use_case,
    "境界テストがない",
)
check(
    "スキップ時にbeginを呼ばない検証がある",
    "repo.attempts.borrow().is_empty()" in use_case,
    "begin未呼び出しの検証がない",
)
check(
    "6未満をAIに渡さない統合テストがある",
    "fn ai_never_sees_candidates_below_the_quality_floor" in use_case,
    "統合テストがない",
)
check(
    "6以上が5件未満のスキップテストがある",
    "fn skips_when_fewer_than_five_candidates_meet_the_quality_floor" in use_case,
    "スキップテストがない",
)

doc12 = read("docs/12_recommendations_and_themes.md")
check(
    "docs/12 に6以上の条件を書く",
    "評価点（財務加点の合計、0-10）が6以上" in doc12
    and "6未満の銘柄はAIの選択肢にせず" in doc12,
    "docs/12 の記述がない",
)
check(
    "docs/12 の母集団の説明に6以上を入れる",
    "評価点6以上の銘柄のうち" in doc12 and "評価点6以上の母集団20件" in doc12,
    "docs/12 の母集団の記述が古い",
)

doc19 = read("docs/19_stock_recommendation_quality.md")
check(
    "docs/19 に母集団の下限の節がある",
    "## レコメンド母集団の下限" in doc19
    and "合計が6以上の銘柄だけ" in doc19,
    "docs/19 の節がない",
)
check(
    "docs/19 に未取得・金融業の上限5を書く",
    "最大5" in doc19 and "同じく上限5" in doc19,
    "docs/19 の例外の記述がない",
)

web = read("web/src/pages/recommend-page.tsx")
check(
    "画面の選定基準に6以上を書く",
    "AIの母集団は評価点（0-10）が6以上の銘柄だけ" in web,
    "選定基準の記述がない",
)

if failures:
    for f in failures:
        print(f"FAIL: {f}", file=sys.stderr)
    sys.exit(1)
print("recommendation quality floor OK")