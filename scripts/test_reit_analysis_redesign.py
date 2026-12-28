#!/usr/bin/env python3
"""fixtures/reit_analysis_redesign.feature の構造契約を確認する。

実モデルを呼ばず、定量判定とAI説明を分離する実装・画面表示の配線が
仕様どおり存在するかを検査する。判定ルール自体は Rust の単体テストで確認する。
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
failures = []


def check(name, ok, detail=""):
    if not ok:
        failures.append(f"{name}: {detail}")


rag = (ROOT / "crates/adapter-batch/src/reit_rag.rs").read_text()
ui = (ROOT / "web/src/components/reit-rag.tsx").read_text()
fixture = (ROOT / "fixtures/reit_analysis_redesign.feature").read_text()
workflow = (ROOT / ".github/workflows/reit-batch.yml").read_text()

for phrase in [
    "定量判定とAI説明の分離",
    "公開済み定量評価から3軸状態を固定する",
    "AIは固定された状態を変更できない",
    "監査対象の出典を含む定量指標は再採点まで採用しない",
    "3軸外の成分出典が監査対象でも総合点を保留する",
    "長文の直後の引用候補も原文と一致する",
    "軸スコアの境界値は数学上の値で判定する",
    "画面は定量根拠と軸ごとの状態名を表示する",
]:
    check("featureにシナリオがある", phrase in fixture, phrase)

# Scenario: 公開済み定量評価から3軸状態を固定する
check("定量評価スナップショットを読む", "reit_scoring_runs" in rag and "reit_scores" in rag and "reit_score_components" in rag, "scoring table reference is missing")
check("軸判定を入力へ固定する", "axis_assessments" in rag and "build_axis_assessments" in rag, "axis assessment builder is missing")
check("定量指標IDを使う", "qmetric:" in rag, "qmetric evidence prefix is missing")
check("AI応答状態を固定判定と照合する", "fixed axis status mismatch" in rag, "fixed-status validation is missing")
check("文章生成プロンプトから出典原データを省く", "ai_axis_assessments" in rag, "compact AI axis input is missing")
check("定量出典の監査保留を採用しない", "audit_hold" in rag and "quarantine_scoring_detail" in rag, "scoring audit quarantine is missing")
check("全成分の出典を総合点の監査対象にする", "FROM reit_score_components WHERE run_id=?" in rag and "metric_key IN" not in rag and "if !AXIS_METRICS" not in rag, "non-axis scoring components are excluded before audit")
check("軸スコア境界の丸め誤差を吸収する", "SCORE_EPSILON" in rag, "score threshold epsilon is missing")
check("full modeでは定量評価公開後に入力確定する", "needs: [gate, build, preflight, reit-rag-archive, reit-scoring]" in workflow and "needs.reit-scoring.result == 'success'" in workflow, "reit-scoring dependency is missing")

# Scenario: 画面は定量根拠と軸ごとの状態名を表示する
for label in ["安定性の目安あり", "借入余裕の目安あり", "割安の目安あり"]:
    check("軸ごとの良好ラベル", label in ui, label)
for label in ["定量評価基準日", "軸スコア", "入力充足率"]:
    check("定量根拠の表示", label in ui, label)

if failures:
    for failure in failures:
        print(f"FAIL: {failure}")
    sys.exit(1)
print("reit analysis redesign contract OK")
