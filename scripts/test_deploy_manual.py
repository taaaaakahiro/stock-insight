#!/usr/bin/env python3
"""fixtures/deploy_manual.feature のシナリオを、workflowと運用文書の構造で検証する。"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
failures = []


def check(name, ok, detail=""):
    if not ok:
        failures.append(f"{name}: {detail}")


def read(path):
    return (ROOT / path).read_text()


feature = read("fixtures/deploy_manual.feature")
for scenario in [
    "main以外ではデプロイしない",
    "CIが成功していないコミットではデプロイしない",
    "デプロイ専用トークンだけを使う",
]:
    check(f"シナリオがある: {scenario}", scenario in feature)

workflow = read(".github/workflows/deploy-manual.yml")
check(
    "CI run の参照に必要な actions:read がある",
    "actions: read" in workflow,
    "permissions に actions: read がない",
)
check(
    "main限定チェックがある",
    '"refs/heads/main"' in workflow and "deploy-manual must run on main" in workflow,
    "main限定チェックがない",
)
check(
    "refとshaはenv経由でshellへ渡す",
    "TARGET_REF: ${{ github.ref }}" in workflow
    and "TARGET_SHA: ${{ github.sha }}" in workflow
    and 'if [ "$TARGET_REF" != "refs/heads/main" ]' in workflow
    and '"${{ github.ref }}"' not in workflow
    and '"${{ github.sha }}"' not in workflow,
    "workflow式がrun内のshellへ直接展開されている",
)
check(
    "対象コミットのCI成功を確認する",
    "gh run list --workflow ci.yml --branch main --commit" in workflow
    and '"success"' in workflow,
    "CI成功チェックがない",
)
validate_pos = workflow.find("name: validate deploy target")
build_pos = workflow.find("name: web build")
check(
    "ビルド前に検証する",
    validate_pos != -1 and build_pos != -1 and validate_pos < build_pos,
    "validate deploy target がweb buildの前にない",
)
check(
    "デプロイ専用シークレットを使う",
    workflow.count("secrets.CLOUDFLARE_DEPLOY_API_TOKEN") >= 2,
    "upload/deployの両方に専用シークレットがない",
)
check(
    "バッチ用シークレットを使わない",
    "secrets.CLOUDFLARE_API_TOKEN" not in workflow,
    "バッチ用CLOUDFLARE_API_TOKENを参照している",
)
check(
    "未設定の専用シークレットで失敗する",
    "CLOUDFLARE_DEPLOY_API_TOKEN is not configured" in workflow,
    "未設定チェックがない",
)

secrets_doc = read("docs/06_secrets_and_repository.md")
check(
    "docs/06に専用トークンと必要権限を書く",
    "CLOUDFLARE_DEPLOY_API_TOKEN" in secrets_doc and "Workers Scripts Write" in secrets_doc,
    "docs/06の記述がない",
)
deploy_doc = read("docs/07_deploy.md")
check(
    "docs/07にmain限定・CI成功・専用トークンを書く",
    "deploy-manual" in deploy_doc
    and "main のコミットだけ" in deploy_doc
    and "CI成功" in deploy_doc
    and "CLOUDFLARE_DEPLOY_API_TOKEN" in deploy_doc,
    "docs/07の記述がない",
)
readme = read("README.md")
check(
    "READMEのシークレット一覧も更新する",
    "CLOUDFLARE_DEPLOY_API_TOKEN" in readme,
    "READMEに専用トークンがない",
)

if failures:
    for f in failures:
        print(f"FAIL: {f}", file=sys.stderr)
    sys.exit(1)
print("deploy manual OK")
