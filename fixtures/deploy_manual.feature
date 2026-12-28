Feature: 手動デプロイworkflowの保護
  docs/07_deploy.md の手動デプロイ要件に対応する。本番反映はmainの
  CI成功済みコミットに限定し、バッチ用とは別のデプロイ専用トークンを使う。

  Scenario: main以外ではデプロイしない
    Given deploy-manual workflowを手動実行する
    When 選択したrefがmainではない
    Then ビルド前に失敗する

  Scenario: CIが成功していないコミットではデプロイしない
    Given deploy-manual workflowをmainで手動実行する
    When 対象コミットのci.ymlが成功していない
    Then ビルド前に失敗する

  Scenario: デプロイ専用トークンだけを使う
    Given deploy-manual workflowを実行する
    When Worker versionをuploadまたはdeployする
    Then CLOUDFLARE_DEPLOY_API_TOKENを使う
    And バッチ用CLOUDFLARE_API_TOKENは使わない
