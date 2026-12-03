-- 直近の株価の動き。スクリーニングで「業績が悪くないのに売られすぎ」た銘柄を探す。D1（SQLite）
-- price_change_3m: 最新終値 ÷ 価格日の3か月前の同日以前でいちばん新しい終値 − 1（比較する終値がなければ NULL）
-- drop_from_high_1y: 1 − 最新終値 ÷ 直近1年の最高終値（0以上、大きいほど高値から下落）
-- （2回目以降は「列がすでにある」で失敗するが、migrate が読み飛ばす）
ALTER TABLE indicators_latest ADD COLUMN price_change_3m REAL;
ALTER TABLE indicators_latest ADD COLUMN drop_from_high_1y REAL;
