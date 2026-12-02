-- 年平均増配率（直近5期以内の年次DPSのCAGR）。レコメンドの順位付けとAI入力に使う
ALTER TABLE indicators_latest ADD COLUMN dividend_growth REAL;
