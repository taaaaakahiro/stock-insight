#!/usr/bin/env python3
"""fixtures/recommendation_raise_basis_and_count.feature のシナリオを、仕様とコードの構造で検証する。

増配の根拠（増配余地が正・連続増配2年以上・累進配当のいずれか）がない銘柄は候補にしない。
10件は上限であってノルマではなく、公開件数に下限はない。検証を通った銘柄が1件でもあれば
その件数で公開し、0件なら生成しない。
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


feature = read("fixtures/recommendation_raise_basis_and_count.feature")
for scenario in [
    "増配の根拠がない銘柄は候補にしない",
    "年平均増配率だけが高い銘柄は候補にしない",
    "おすすめが10件未満なら少ない件数で公開する",
    "有効な答えが1件でも公開する",
    "有効な答えが0件なら生成しない",
]:
    check(f"シナリオがある: {scenario}", scenario in feature)

domain = read("crates/domain/src/recommend.rs")
check(
    "候補の条件に増配の根拠がある",
    re.search(
        r"fn is_eligible\(&self\) -> bool \{[^}]*&& self\.raise_basis\(\)",
        domain,
        re.S,
    )
    is not None,
    "is_eligible が raise_basis を見ていない",
)
check(
    "公開件数の下限は1（下限なし。0件だけ保存しない）",
    re.search(r"pub const MIN_PICKS: usize = 1;", domain) is not None,
    "MIN_PICKS が1でない",
)
check(
    "増配の根拠なしを外すドメインテストがある",
    "増配の根拠（増配余地・連続増配2年以上・累進配当）がなければ候補にしない" in domain,
    "is_eligible のテストがない",
)
check(
    "1件でも保存するドメインテストがある",
    "fn saves_even_a_single_valid_pick" in domain,
    "validate_reranked のテストがない",
)

use_case = read("crates/usecase/src/recommend.rs")
for name, needle in [
    ("増配の根拠がない銘柄をAIに渡さない統合テストがある", "fn candidates_without_a_raise_basis_are_not_in_the_pool"),
    ("10件未満をそのまま保存する統合テストがある", "fn fewer_than_ten_valid_picks_are_saved_as_is"),
]:
    check(name, needle in use_case, "テストがない")

prompt = read("crates/adapter-cf/src/recommend.rs")
check(
    "プロンプトが全件返答を許さない",
    "全件返しても構いません" not in prompt,
    "「全件返しても構いません」が残っている",
)
check(
    "プロンプトに10件は上限で水増ししない指示がある",
    "無理に10件選ばないでください" in prompt,
    "件数の指示がない",
)
check(
    "プロンプトに増配の期待がない銘柄を選ばない指示がある",
    "増配の期待がないと判断した銘柄は選ばないでください" in prompt,
    "増配の指示がない",
)

doc12 = read("docs/12_recommendations_and_themes.md")
check(
    "docs/12 に増配の根拠の候補条件を書く",
    "増配の根拠（下表の raise basis" in doc12 and "増配の根拠がない銘柄は候補にせず" in doc12,
    "docs/12 の候補条件がない",
)
check(
    "docs/12 に増配率だけでは候補にしないと書く",
    "増配率だけが高い銘柄は候補にしない" in doc12,
    "docs/12 の増配率の記述がない",
)
check(
    "docs/12 に件数のルールを書く",
    "公開件数に下限はなく" in doc12 and "無理に10件へ水増ししない" in doc12,
    "docs/12 の件数の記述がない",
)

web = read("web/src/pages/recommend-page.tsx")
check(
    "画面の選定基準に増配の根拠を書く",
    "増配の根拠（方針との乖離・2年以上の連続増配・累進配当のいずれか）がある銘柄が候補" in web,
    "選定基準の記述がない",
)
check(
    "画面の選定基準に件数のルールを書く",
    "おすすめが10件に満たない場合は少ない件数で表示する" in web,
    "件数の記述がない",
)

if failures:
    for f in failures:
        print(f"FAIL: {f}", file=sys.stderr)
    sys.exit(1)
print("recommendation raise basis and count OK")
