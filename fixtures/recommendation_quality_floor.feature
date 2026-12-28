Feature: AIレコメンドの母集団を評価点6以上に絞る
  docs/12_recommendations_and_themes.md と docs/19_stock_recommendation_quality.md の
  「レコメンド母集団の下限」に対応する。AIに渡す候補と公開レコメンドは、評価点
  （財務加点の合計、0-10）が6以上の銘柄だけにする。

  Scenario: 評価点6の銘柄はAIの母集団に入る
    Given 候補に評価点6の銘柄がある
    When AIレコメンドを生成する
    Then その銘柄はAIへの入力に含まれる

  Scenario: 評価点5の銘柄はAIの母集団に入らない
    Given 候補に評価点5の銘柄があり、評価点6以上の銘柄が5件以上ある
    When AIレコメンドを生成する
    Then 評価点5の銘柄はAIへの入力に含まれない
    And 公開レコメンドにも含まれない

  Scenario: 評価点6以上が5件未満なら生成しない
    Given 候補に評価点6以上の銘柄が4件しかない
    When AIレコメンドを生成する
    Then AIは呼ばれない
    And その日の公開レコメンドは更新されない（旧版が残る）

  Scenario: 過去の履歴は変更しない
    Given 評価点5の銘柄を含む過去の公開レコメンドがある
    When 新しい基準でレコメンドを生成する
    Then 過去の履歴のその回は変更されない
    And 最新画面には評価点6以上の銘柄だけが表示される