---
name: feature-implementation
description: stock-insightリポジトリで機能追加・挙動変更を行うときの標準手順。仕様書更新→実装→Gherkin E2Eテスト→不整合チェック→PR作成をこの順で行い、各ステップの確認方法を定型化する。
version: 0.1.0
---

# 機能実装の標準パイプライン

対象リポジトリ: `taaaaakahiro/stock-insight`

機能追加・挙動変更を行うときは、以下のステップを順番に実行する。`spec-first` スキルのルールに従いつつ、手順をこのスキルで定型化する。

## ステップ1: 影響する仕様書の特定

- `docs/index.md` と変更対象のコードから、更新すべき `docs/*.md` を特定する。
- 主な対応: API・スクリーニング → `10_api.md`、バッチ/CLI → `13_batch_operations.md`、データモデル → `11_data_model.md`、レコメンド → `12_recommendations_and_themes.md` / `19_stock_recommendation_quality.md`、REIT → `09_reit_debt.md` / `17_reit_analysis.md` / `20_reit_scoring.md`、検証手順 → `14_development_and_testing.md`。
- 機能要件だけでなく非機能要件（性能・セキュリティ・可用性・保守性）に影響がある場合は `02_non_functional_requirements.md` も確認・更新する。

## ステップ2: 仕様書を先に修正

- コードより先に `docs/*.md` を確定させる。仕様書にない振る舞いは実装しない。

## ステップ3: 実装

- 仕様書に基づいて実装する。既存のコード規約・構成（crates/ のレイヤ分け）に従う。

## ステップ4: E2E テスト（Gherkin 記法）

- E2E テストケースは Gherkin 記法で定義する。雛形:

```gherkin
Feature: <機能名>
  Scenario: <シナリオ名>
    Given <前提条件>
    When <操作・実行>
    Then <期待結果>
```

- Feature ファイルは `fixtures/` または対象crateのテストディレクトリに `<feature>.feature` として配置し、対応する実行側テスト（`scripts/test_*.py` または `cargo test`）でシナリオを検証する。
- 追加した検証コマンドは `docs/14_development_and_testing.md` にも記載する。

## ステップ5: 不整合チェック

- `python3 scripts/test_docs_consistency.py` を実行し、仕様書とコードの乖離がないことを確認する。
- 追加機能と他の仕様（`docs/` 全体）との矛盾を目視で照合する。矛盾があればより良い方に統一し、PR本文でどちらを正としたか一言説明する。
- `cargo test` と関連する `scripts/test_*.py` を実行して全グリーンを確認する。

## ステップ6: PR 作成

- ブランチは `feat/`・`fix/` 等の接頭辞で命名（`devin/` 始まりは使わない）。
- PR本文には、更新した仕様書ファイルと対応するコード変更の対応関係を簡潔に記載する。
