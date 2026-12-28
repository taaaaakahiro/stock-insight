Feature: J-REITランキングの株価表示
  docs/20_reit_scoring.md と docs/10_api.md の画面・API仕様に対応する。

  Scenario: 価格時点列ではなく株価を表示する
    Given 公開済みのJ-REIT定量評価がある
    When スクリーニングのREITタブでランキングを開く
    Then 「株価」列に採用した終値を円/口で表示する
    And 独立した「価格時点」列は表示しない
    And 価格基準日の補助表示はランキング表に出さない

  Scenario: 既存スナップショットからも株価を返す
    Given summary_json に株価を持たない公開済みスナップショットがある
    And detail_json の values.price.value に終値がある
    When ランキングAPIが銘柄行を読む
    Then 応答の要約に株価を含める
    And 株価がない銘柄はnullで返す
    And 一覧取得ではdetail_json全文を読まない
