Feature: REIT参考順位と固定金利割合の表示
  docs/20_reit_scoring.md と docs/09_reit_debt.md の仕様に対応する。

  Scenario: 充足率が低いだけの銘柄は参考順位に含める
    Given データ充足率が20%以上で暫定理由が低充足率だけの銘柄がある
    When 定量評価スナップショットを計算する
    Then reference_ranks と reference_sector_ranks に順位が入る
    And 正式順位の ranks と sector_ranks には入らない

  Scenario: 価格や開示が古い銘柄は参考順位に含めない
    Given データ充足率が20%以上でも価格または財務開示が古い銘柄がある
    When 定量評価スナップショットを計算する
    Then その銘柄の reference_ranks と reference_sector_ranks は空のままになる

  Scenario: 評価基準日で確定分配が古くなった銘柄は参考順位に含めない
    Given 株価日には270日以内だが評価基準日には270日を超える確定分配がある
    When 定量評価スナップショットを計算する
    Then その銘柄の reference_ranks と reference_sector_ranks は空のままになる

  Scenario: 画面は参考順位を順位の列に表示する
    Given 公開済みの定量評価に参考順位がある
    When ユーザーがスクリーニングのREITタブを開く
    Then 全体 / 用途順位の列に参考順位を表示する
    And 参考順位が暫定的な比較である注記を表示する

  Scenario: 固定金利割合は確認分だけを分子にする
    Given 固定明記・スワップ固定・投資法人債・記載なしの借入がある
    When ユーザーが借入・物件タブを開く
    Then 固定明記とスワップ固定だけを分子にした固定金利の割合を表示する
    And 分母は貸借対照表の有利子負債とする
    And 投資法人債と記載なしは分子に含めない

  Scenario: 借入明細の照合が取れないときは固定金利割合を出さない
    Given 借入明細の合計が貸借対照表と一致しない
    When ユーザーが借入・物件タブを開く
    Then 固定金利の割合（確認分）は未取得として表示する
