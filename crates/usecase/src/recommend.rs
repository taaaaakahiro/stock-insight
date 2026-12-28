//! AIレコメンド（F7）: 日次バッチのあとにルールで候補を絞って3段階の評価を付け、上位 RERANK_POOL 件を
//! Workers AI に渡し、AI が選んで並べ替えた順に理由を付けさせて保存する。候補外のコード・壊れた分
//! （理由がない・空など）は捨て、正しい分が1件もなければ保存しない。公開件数に下限はなく、
//! 10件は上限で、おすすめできる銘柄が少なければ少ない件数で公開する

use crate::screening::{DataStatus, StockRow};
use crate::PortError;
use domain::calendar::batch_date;
use domain::dividend_policy::{PolicyGap, PolicyLevel};
use domain::recommend::{
    select_candidates, validate_reranked, Candidate, Grade, Pick, RawPick, MIN_AI_QUALITY_SCORE,
    MIN_PICKS, RERANK_POOL,
};

/// 保存した1日分
#[derive(Debug, Clone, PartialEq)]
pub struct Recommendations {
    /// 株価の日付（指標の price_date）
    pub date: String,
    pub model: String,
    pub created_at: i64,
    /// 画面のボタンで作り直した分なら true（Cron で作った分と、列を足す前の分は false）
    pub manual: bool,
    /// 順位順
    pub rows: Vec<RecommendationRow>,
}

/// 保存の元: 19:30 JST の Cron か、画面のボタン
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Cron,
    Manual,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Cron => "cron",
            Source::Manual => "manual",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecommendationRow {
    pub quality_json: Option<String>,
    pub rank: u32,
    /// 3段階の評価（評価を付ける前に保存した日の分は None）
    pub grade: Option<Grade>,
    pub reason: String,
    /// 当たっている注目テーマの名前（今の照合結果）
    pub themes: Vec<String>,
    pub stock: StockRow,
}

/// AI に並べ替えと理由を依頼する1銘柄: ルールで決めた暫定順位・評価と、その根拠
#[derive(Debug, Clone, PartialEq)]
pub struct Explain {
    /// ルール順位（AI が参照する暫定の並び。公開順位は AI の返答順）
    pub rank: u32,
    pub grade: Grade,
    pub stock: StockRow,
    /// 会社の配当方針との乖離（方針がないか満たしていれば None）
    pub gap: Option<PolicyGap>,
    /// 有報・半期報告書の配当方針の文（DOE・配当性向の数字を拾った文）
    pub phrases: Vec<String>,
    /// 当たっている注目テーマの名前
    pub themes: Vec<String>,
}

pub trait RecommendRepository {
    /// 直近のバッチ（F8 と同じ）
    async fn latest_run(&self) -> Result<Option<DataStatus>, PortError>;
    /// ルールに合いそうな株式（種類が株式で、バリュー株か「5年連続配当かつ通期黒字」）。最終判定は domain で行う
    async fn candidates(&self) -> Result<Vec<StockRow>, PortError>;
    /// 銘柄ごとの配当方針の文（有報・半期報告書の DOE・配当性向の数字を拾った文）。(コード, 文) の列
    async fn policy_phrases(&self, codes: &[String]) -> Result<Vec<(String, String)>, PortError>;
    /// 注目テーマに当たっている銘柄（コード, テーマ名）の列（全銘柄分。表は小さい）
    async fn themes(&self) -> Result<Vec<(String, String)>, PortError>;
    /// その日の結果がすでにあるか
    async fn exists(&self, date: &str) -> Result<bool, PortError>;
    /// AI を呼ぶ前に全入力を固定保存する。
    async fn begin(&self, attempt: &Attempt<'_>) -> Result<i64, PortError>;
    /// 検証済みの結果を公開する。入力と旧runは変更しない。
    async fn publish(&self, id: i64, response: &str, picks: &[Pick]) -> Result<(), PortError>;
    async fn fail(&self, id: i64, response: Option<&str>, error: &str) -> Result<(), PortError>;
    /// 最新日の結果（銘柄名と最新の指標つき）
    async fn latest(&self) -> Result<Option<Recommendations>, PortError>;
}

pub struct Attempt<'a> {
    pub date: &'a str,
    pub batch_id: &'a str,
    pub model: &'a str,
    pub prompt_version: &'a str,
    pub request: &'a str,
    pub candidates: &'a [StockRow],
    pub themes: &'a [(String, String)],
    pub now: i64,
    pub manual: bool,
}

pub const RULE_VERSION: &str = "graded-dividend-financial-v7";

/// AI（Workers AI）。ルールで絞った候補と暫定順位・評価・根拠を渡して、AI が選んで並べ替えた
/// 銘柄ごとの理由の文章を受け取る。返答の並びが公開順位になる
pub trait Recommender {
    fn model(&self) -> &str;
    fn prompt_version(&self) -> &str {
        "explain-grade-financial-v6"
    }
    fn request(&self, picks: &[Explain]) -> String;
    /// 保存済みの入力を使い、解析に失敗しても応答本文を返す。
    async fn explain_recorded(
        &self,
        picks: &[Explain],
        request: &str,
    ) -> Result<(String, Result<Vec<RawPick>, PortError>), PortError>;
}

/// 一覧の1行から、候補の判定に使う値だけを取り出す。`themed` は注目テーマに当たっているか
pub fn candidate_of(r: &StockRow, themed: bool) -> Candidate {
    let gap = r.policy_gap();
    Candidate {
        code: r.code.clone(),
        quality_score: quality_score(r).total(),
        dividend_yield: r.dividend_yield,
        is_value: r.is_value,
        yield_cheap: r.valuation == "cheap",
        dividend_every_year: r.dividend_every_year,
        no_loss_years: r.no_loss_years,
        no_quarterly_loss: r.no_quarterly_loss,
        profit_uptrend: r.profit_uptrend,
        payout_ratio: r.payout_ratio,
        pbr: r.pbr,
        dividend_cut: r.dividend_cut,
        consecutive_increases: r.consecutive_increases,
        dividend_growth: r.dividend_growth,
        progressive_dividend: r.progressive_dividend,
        policy_upside: gap.as_ref().map(|g| g.upside),
        policy_floor_breach: gap.is_some_and(|g| g.level == PolicyLevel::Floor),
        op_growth_q: r.op_growth_q,
        op_growth_ttm: r.op_growth_ttm,
        profit_one_off: r.profit_one_off,
        themed,
    }
}

/// ルールによる候補の絞り込みと順位づけ（株式だけ）。AIに渡す上位 RERANK_POOL 件への
/// 切り詰めは build_and_save で行う（ここでは全候補をルール順で返す）。`themes` は (コード, テーマ名) の列
pub fn candidates_of(rows: &[StockRow], themes: &[(String, String)]) -> Vec<Candidate> {
    let all: Vec<Candidate> = rows
        .iter()
        .filter(|r| r.kind == "stock")
        .map(|r| candidate_of(r, themes.iter().any(|(code, _)| *code == r.code)))
        .collect();
    select_candidates(&all)
}

/// 1銘柄に当たっているテーマ名
fn themes_of(themes: &[(String, String)], code: &str) -> Vec<String> {
    themes
        .iter()
        .filter(|(c, _)| c == code)
        .map(|(_, name)| name.clone())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// 何もしなかった理由
    Skipped(String),
    Saved {
        date: String,
        picks: usize,
        /// AI の答えのうち捨てた分（ログに出す）
        dropped: Vec<String>,
    },
}

/// その日のバッチが成功していて、まだ結果がなければ生成して保存する（19:30 JST の Cron）
pub async fn generate<R: RecommendRepository, A: Recommender>(
    repo: &R,
    ai: &A,
    now: i64,
) -> Result<Outcome, PortError> {
    let Some(run) = repo.latest_run().await? else {
        return Ok(Outcome::Skipped("no batch run yet".into()));
    };
    // GitHub の日次ジョブの上限（340分）を過ぎた記録は実行中とは表示しない。
    // 指標が部分保存の可能性があるため、成功扱いにせず再計算を待つ。
    if run.status == "running" && now.saturating_sub(run.started_at) > 6 * 60 * 60 {
        return Ok(Outcome::Skipped(
            "batch interrupted; recompute indicators".into(),
        ));
    }
    if run.status != "succeeded" {
        return Ok(Outcome::Skipped(format!(
            "latest batch {} is {}",
            run.run_id, run.status
        )));
    }
    let today = batch_date(now);
    if run.finished_at.map(batch_date) != Some(today) {
        return Ok(Outcome::Skipped(format!(
            "latest batch {} did not finish today",
            run.run_id
        )));
    }
    let Some(date) = run.latest_price_date else {
        return Ok(Outcome::Skipped("no prices yet".into()));
    };
    if repo.exists(&date).await? {
        return Ok(Outcome::Skipped(format!("already generated for {date}")));
    }
    build_and_save(repo, ai, &date, &run.run_id, now, Source::Cron).await
}

/// 画面のボタン: 直近のバッチが成功していれば（今日でなくてもよい）、その株価の日付の結果を作り直す。
/// その日の行があれば消して入れ替える。回数の上限は設けない（押せるのは管理者だけ）
pub async fn regenerate<R: RecommendRepository, A: Recommender>(
    repo: &R,
    ai: &A,
    now: i64,
) -> Result<Outcome, PortError> {
    let Some(run) = repo.latest_run().await? else {
        return Ok(Outcome::Skipped("no batch run yet".into()));
    };
    // GitHub の日次ジョブの上限（340分）を過ぎた記録は実行中とは表示しない。
    // 指標が部分保存の可能性があるため、成功扱いにせず再計算を待つ。
    if run.status == "running" && now.saturating_sub(run.started_at) > 6 * 60 * 60 {
        return Ok(Outcome::Skipped(
            "batch interrupted; recompute indicators".into(),
        ));
    }
    if run.status != "succeeded" {
        return Ok(Outcome::Skipped(format!(
            "latest batch {} is {}",
            run.run_id, run.status
        )));
    }
    let Some(date) = run.latest_price_date else {
        return Ok(Outcome::Skipped("no prices yet".into()));
    };
    build_and_save(repo, ai, &date, &run.run_id, now, Source::Manual).await
}

/// ルール候補から、評価点（0-10）が下限以上のものだけを残す。評価点は推薦時の
/// 財務加点の合計で、6未満の銘柄はAIの選択肢にせず、保存される候補・公開
/// レコメンドからも外す。
fn filter_ai_pool(candidates: &[Candidate]) -> Vec<Candidate> {
    candidates
        .iter()
        .filter(|c| c.quality_score >= MIN_AI_QUALITY_SCORE)
        .cloned()
        .collect()
}

/// 候補を絞って評価を付け、上位 RERANK_POOL 件を AI に渡して並べ替えと理由を受け、保存する
/// （generate と regenerate の共通部分）。公開順位は AI の返答順、評価はルールのまま
async fn build_and_save<R: RecommendRepository, A: Recommender>(
    repo: &R,
    ai: &A,
    date: &str,
    batch_id: &str,
    now: i64,
    source: Source,
) -> Result<Outcome, PortError> {
    let rows = repo.candidates().await?;
    let themes = repo.themes().await?;
    // AIの母集団は評価点6以上の候補だけ。6未満はAIに渡さず、公開レコメンドにもならない。
    let mut picks = filter_ai_pool(&candidates_of(&rows, &themes));
    if picks.len() < MIN_PICKS {
        return Ok(Outcome::Skipped(format!(
            "only {} candidates with quality score >= {MIN_AI_QUALITY_SCORE} (need {MIN_PICKS})",
            picks.len()
        )));
    }
    // 比較に使う上位50候補を、ルール順位と当日の指標ごと固定する。
    let snapshots: Vec<StockRow> = picks
        .iter()
        .take(50)
        .filter_map(|c| rows.iter().find(|r| r.code == c.code).cloned())
        .collect();
    picks.truncate(RERANK_POOL);
    let codes: Vec<String> = picks.iter().map(|c| c.code.clone()).collect();
    let phrases = repo.policy_phrases(&codes).await?;
    let explains: Vec<Explain> = picks
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let stock = rows.iter().find(|r| r.code == c.code)?.clone();
            Some(Explain {
                rank: i as u32 + 1,
                grade: c.grade(),
                gap: stock.policy_gap(),
                phrases: phrases
                    .iter()
                    .filter(|(code, _)| *code == c.code)
                    .map(|(_, p)| p.clone())
                    .collect(),
                themes: themes_of(&themes, &c.code),
                stock,
            })
        })
        .collect();
    let request = ai.request(&explains);
    let id = repo
        .begin(&Attempt {
            date,
            batch_id,
            model: ai.model(),
            prompt_version: ai.prompt_version(),
            request: &request,
            candidates: &snapshots,
            themes: &themes,
            now,
            manual: source == Source::Manual,
        })
        .await?;
    let (response, raw) = match ai.explain_recorded(&explains, &request).await {
        Ok(value) => value,
        Err(e) => {
            repo.fail(id, None, &e.0).await?;
            return Err(e);
        }
    };
    let v = match raw
        .and_then(|raw| validate_reranked(&raw, &picks).map_err(|e| PortError(format!("ai: {e}"))))
    {
        Ok(value) => value,
        Err(e) => {
            repo.fail(id, Some(&response), &e.0).await?;
            return Err(e);
        }
    };
    if let Err(e) = repo.publish(id, &response, &v.picks).await {
        repo.fail(id, Some(&response), &e.0).await?;
        return Err(e);
    }
    Ok(Outcome::Saved {
        date: date.to_string(),
        picks: v.picks.len(),
        dropped: v.dropped.iter().map(|d| d.to_string()).collect(),
    })
}

pub async fn latest<R: RecommendRepository>(
    repo: &R,
) -> Result<Option<Recommendations>, PortError> {
    repo.latest().await
}

/// Policy scores are computed before truncating the shortlist and before AI.
pub fn quality_score(r: &StockRow) -> domain::financial_quality::QualityScore {
    use domain::financial_quality::{general_company, QualityScore};
    let f = r
        .financial_quality
        .as_ref()
        .filter(|_| general_company(r.sector33.as_deref()));
    QualityScore {
        value: if r.per.is_some_and(|p| p.is_finite() && p > 0.0 && p <= 10.0) {
            2
        } else {
            0
        },
        financial: f.map_or(0, |f| f.financial_score()),
        earnings: u8::from(r.no_loss_years == Some(true))
            + u8::from(r.profit_uptrend == Some(true))
            + u8::from(f.is_some_and(|f| f.positive_operating_cf_3y == Some(true))),
        dividend: if r.dividend_cut == Some(true) {
            0
        } else {
            u8::from(
                r.payout_ratio
                    .is_some_and(|p| p.is_finite() && p > 0.0 && p <= 0.5),
            ) + u8::from(f.is_some_and(|f| f.covers_dividend()))
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests_support::block_on;
    use std::cell::RefCell;

    struct Fake {
        run: Option<DataStatus>,
        rows: Vec<StockRow>,
        existing: Vec<String>,
        saved: RefCell<Vec<(String, String, Vec<Pick>)>>,
        snapshots: RefCell<Vec<Vec<String>>>,
        asked_phrases: RefCell<Vec<String>>,
        themes: Vec<(String, String)>,
        saved_how: RefCell<Vec<(Source, bool)>>,
        attempts: RefCell<Vec<(String, String, bool)>>,
        failures: RefCell<Vec<Option<String>>>,
    }

    impl RecommendRepository for Fake {
        async fn latest_run(&self) -> Result<Option<DataStatus>, PortError> {
            Ok(self.run.clone())
        }
        async fn candidates(&self) -> Result<Vec<StockRow>, PortError> {
            Ok(self.rows.clone())
        }
        async fn policy_phrases(
            &self,
            codes: &[String],
        ) -> Result<Vec<(String, String)>, PortError> {
            self.asked_phrases
                .borrow_mut()
                .extend(codes.iter().cloned());
            Ok(vec![(codes[0].clone(), "DOE3.5%を下限とします。".into())])
        }
        async fn themes(&self) -> Result<Vec<(String, String)>, PortError> {
            Ok(self.themes.clone())
        }
        async fn exists(&self, date: &str) -> Result<bool, PortError> {
            Ok(self.existing.iter().any(|d| d == date))
        }
        async fn begin(&self, a: &Attempt<'_>) -> Result<i64, PortError> {
            self.snapshots
                .borrow_mut()
                .push(a.candidates.iter().map(|r| r.code.clone()).collect());
            self.attempts
                .borrow_mut()
                .push((a.date.into(), a.model.into(), a.manual));
            Ok(self.attempts.borrow().len() as i64)
        }
        async fn publish(&self, id: i64, _response: &str, picks: &[Pick]) -> Result<(), PortError> {
            let a = self.attempts.borrow()[id as usize - 1].clone();
            self.saved.borrow_mut().push((a.0, a.1, picks.to_vec()));
            self.saved_how
                .borrow_mut()
                .push((if a.2 { Source::Manual } else { Source::Cron }, a.2));
            Ok(())
        }
        async fn fail(
            &self,
            _id: i64,
            response: Option<&str>,
            _error: &str,
        ) -> Result<(), PortError> {
            self.failures.borrow_mut().push(response.map(str::to_owned));
            Ok(())
        }
        async fn latest(&self) -> Result<Option<Recommendations>, PortError> {
            Ok(None)
        }
    }

    /// 渡された銘柄すべてに理由を返す偽の AI。渡されたものを覚えておく
    struct EchoAi {
        broken: bool,
        seen: RefCell<Vec<Explain>>,
    }

    fn echo() -> EchoAi {
        EchoAi {
            broken: false,
            seen: RefCell::new(vec![]),
        }
    }

    /// 決まった答えを返す偽の AI
    struct FixedAi(Vec<RawPick>);

    impl Recommender for FixedAi {
        fn model(&self) -> &str {
            "fake-model"
        }
        fn request(&self, _picks: &[Explain]) -> String {
            "fixed-input".into()
        }
        async fn explain_recorded(
            &self,
            _picks: &[Explain],
            request: &str,
        ) -> Result<(String, Result<Vec<RawPick>, PortError>), PortError> {
            assert_eq!(request, "fixed-input");
            Ok(("fixed-response".into(), Ok(self.0.clone())))
        }
    }

    impl Recommender for EchoAi {
        fn model(&self) -> &str {
            "fake-model"
        }
        fn request(&self, picks: &[Explain]) -> String {
            picks
                .iter()
                .map(|p| p.stock.code.as_str())
                .collect::<Vec<_>>()
                .join(",")
        }
        async fn explain_recorded(
            &self,
            picks: &[Explain],
            request: &str,
        ) -> Result<(String, Result<Vec<RawPick>, PortError>), PortError> {
            assert_eq!(request, self.request(picks));
            if self.broken {
                return Ok((
                    "broken-response".into(),
                    Err(PortError("ai: bad json".into())),
                ));
            }
            self.seen.borrow_mut().extend(picks.iter().cloned());
            Ok((
                "echo-response".into(),
                Ok(picks
                    .iter()
                    .map(|p| RawPick {
                        code: p.stock.code.clone(),
                        reason: format!("{} は割安", p.stock.code),
                    })
                    .collect()),
            ))
        }
    }

    // 2026-10-21 12:00 UTC（21:00 JST）
    const NOW: i64 = 1_792_584_000;

    fn run(status: &str, finished_at: i64) -> Option<DataStatus> {
        Some(DataStatus {
            run_id: "r1".into(),
            started_at: finished_at - 600,
            finished_at: Some(finished_at),
            status: status.into(),
            latest_price_date: Some("2026-10-21".into()),
            latest_fin_date: None,
        })
    }

    fn row(code: &str, y: f64, value: bool) -> StockRow {
        StockRow {
            financial_quality: None,
            code: code.into(),
            price: 1000.0,
            price_date: "2026-10-21".into(),
            dividend: None,
            dividend_basis: None,
            dividend_total: None,
            dividend_special: None,
            dividend_commemorative: None,
            dividend_source: None,
            dividend_yield: Some(y),
            yield_percentile: None,
            pbr: None,
            per: None,
            payout_ratio: None,
            doe: None,
            consecutive_increases: None,
            dividend_growth: None,
            operating_margin: None,
            no_loss_years: Some(true),
            profit_uptrend: None,
            valuation: "cheap".into(),
            fetched_at: 0,
            name: None,
            kind: "stock".into(),
            market: None,
            sector33: None,
            size_class: None,
            dividend_every_year: Some(true),
            no_quarterly_loss: None,
            is_value: Some(value),
            data_years: Some(5),
            sales_growth: None,
            op_growth: None,
            dividend_cut: None,
            progressive_dividend: None,
            no_dividend_cut: None,
            doe_floor: None,
            doe_goal: None,
            doe_forecast: None,
            payout_floor: None,
            payout_goal: None,
            payout_forecast: None,
            op_growth_q: None,
            net_growth_q: None,
            op_growth_ttm: None,
            profit_one_off: None,
            price_change_3m: None,
            drop_from_high_1y: None,
            reit: None,
        }
    }

    /// 評価点6・3段階評価「注目」の基準行。財務データはあるが、配当余力は付けない
    /// （quality の dividend は0、earnings は1）。増配の根拠は連続増配2年だけ付ける
    /// （年平均増配率は付けないので推奨にはならず「注目」のまま）。
    fn base_quality(r: &mut StockRow) {
        use domain::financial_quality::FinancialQuality;
        r.sector33 = Some("情報・通信業".into());
        r.per = Some(8.0);
        r.financial_quality = Some(FinancialQuality {
            cash: Some(100.0),
            debt: Some(0.0),
            liabilities: Some(10.0),
            assets: Some(150.0),
            equity: Some(140.0),
            operating_cf: Some(100.0),
            positive_operating_cf_3y: Some(false),
            investing_cf: Some(-80.0),
            dividends_paid: Some(100.0),
            evidence_json: String::new(),
        });
        r.payout_ratio = None;
        r.no_loss_years = Some(true);
        r.profit_uptrend = None;
        r.consecutive_increases = Some(2);
        r.dividend_growth = None;
    }

    /// 評価点5（財務0・稼ぐ力3・配当0・割安2）だが、増配の根拠と業績の質で
    /// 「強く推奨」になる行。下限のフィルタがないとAIの先頭に入る。
    fn low_quality_strong(code: &str) -> StockRow {
        let mut r = row(code, 0.03, true);
        use domain::financial_quality::FinancialQuality;
        r.sector33 = Some("情報・通信業".into());
        r.per = Some(8.0);
        r.financial_quality = Some(FinancialQuality {
            cash: Some(0.0),
            debt: Some(1000.0),
            liabilities: Some(1000.0),
            assets: Some(1000.0),
            equity: Some(0.0),
            operating_cf: Some(0.0),
            positive_operating_cf_3y: Some(true),
            investing_cf: Some(-50.0),
            dividends_paid: Some(100.0),
            evidence_json: String::new(),
        });
        r.payout_ratio = None;
        r.no_loss_years = Some(true);
        r.profit_uptrend = Some(true);
        r.op_growth_q = Some(0.1);
        r.op_growth_ttm = Some(0.05);
        r.profit_one_off = Some(false);
        r.consecutive_increases = Some(3);
        r.dividend_growth = Some(0.1);
        r.doe = Some(0.02);
        r.doe_floor = Some(0.03);
        r
    }

    fn fake(run: Option<DataStatus>, n: usize) -> Fake {
        Fake {
            run,
            rows: (0..n)
                .map(|i| {
                    let mut r = row(&format!("{}", 5000 + i), 0.03, i % 2 == 0);
                    base_quality(&mut r);
                    r
                })
                .collect(),
            existing: vec![],
            saved: RefCell::new(vec![]),
            snapshots: RefCell::new(vec![]),
            asked_phrases: RefCell::new(vec![]),
            themes: vec![],
            saved_how: RefCell::new(vec![]),
            attempts: RefCell::new(vec![]),
            failures: RefCell::new(vec![]),
        }
    }

    #[test]
    fn quality_policy_boundaries_and_financial_sector() {
        let mut r = row("1234", 0.03, true);
        r.per = Some(10.0);
        r.sector33 = Some("情報・通信業".into());
        r.financial_quality = Some(domain::financial_quality::FinancialQuality {
            cash: Some(100.0),
            debt: Some(0.0),
            liabilities: Some(10.0),
            assets: Some(150.0),
            equity: Some(140.0),
            ..Default::default()
        });
        assert_eq!(quality_score(&r).value, 2);
        assert_eq!(quality_score(&r).financial, 3);
        r.per = Some(10.01);
        assert_eq!(quality_score(&r).value, 0);
        r.per = Some(-1.0);
        assert_eq!(quality_score(&r).value, 0);
        r.per = Some(f64::NAN);
        assert_eq!(quality_score(&r).value, 0);
        r.sector33 = Some("銀行業".into());
        assert_eq!(quality_score(&r).financial, 0);
        r.dividend_cut = Some(true);
        assert_eq!(quality_score(&r).dividend, 0);
    }

    #[test]
    fn saves_ten_picks_after_a_successful_batch() {
        let mut repo = fake(run("succeeded", NOW - 3600), 30);
        // 5003 だけ方針の下限を割っていて業績も良く増配の実績もある → 強く推奨で1位
        let strong = &mut repo.rows[3];
        strong.doe = Some(0.028);
        strong.doe_floor = Some(0.035);
        strong.op_growth_q = Some(0.12);
        strong.op_growth_ttm = Some(0.08);
        strong.profit_one_off = Some(false);
        strong.dividend_growth = Some(0.1);
        let ai = echo();
        let out = block_on(generate(&repo, &ai, NOW)).unwrap();
        assert_eq!(
            out,
            Outcome::Saved {
                date: "2026-10-21".into(),
                picks: 10,
                dropped: vec![],
            }
        );
        let saved = repo.saved.borrow();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].1, "fake-model");
        assert_eq!(saved[0].2[0].rank, 1);
        assert_eq!(saved[0].2[0].code, "5003", "評価の高い銘柄が先");
        assert_eq!(repo.saved_how.borrow()[0], (Source::Cron, false));
        assert_eq!(saved[0].2[0].grade, Grade::Strong);
        assert_eq!(saved[0].2[1].grade, Grade::Watch);

        let seen = ai.seen.borrow();
        assert_eq!(
            seen.len(),
            RERANK_POOL,
            "並べ替えの母集団として上位20件を AI に渡す"
        );
        assert_eq!(seen[0].rank, 1);
        assert_eq!(seen[0].gap.as_ref().map(|g| g.key()), Some("doe_floor"));
        assert_eq!(seen[0].phrases, vec!["DOE3.5%を下限とします。".to_string()]);
        assert!(seen[1].phrases.is_empty());
        assert!(seen[0].themes.is_empty());
        assert_eq!(
            repo.asked_phrases.borrow().len(),
            RERANK_POOL,
            "方針の文は母集団の銘柄の分だけ読む"
        );
    }

    #[test]
    fn ai_pool_keeps_only_quality_six_and_above() {
        let candidates: Vec<Candidate> = vec![
            Candidate {
                code: "1".into(),
                quality_score: 5,
                ..Default::default()
            },
            Candidate {
                code: "2".into(),
                quality_score: 6,
                ..Default::default()
            },
            Candidate {
                code: "3".into(),
                quality_score: 10,
                ..Default::default()
            },
            Candidate {
                code: "4".into(),
                quality_score: 0,
                ..Default::default()
            },
        ];
        let filtered = filter_ai_pool(&candidates);
        assert_eq!(
            filtered.iter().map(|c| c.code.as_str()).collect::<Vec<_>>(),
            vec!["2", "3"],
            "6未満を落とし、残りはルール順を保つ"
        );
    }

    #[test]
    fn ai_never_sees_candidates_below_the_quality_floor() {
        let mut repo = fake(run("succeeded", NOW - 3600), 30);
        // 5000 は評価点5だが「強く推奨」。フィルタがないとAIの先頭になる。
        repo.rows[0] = low_quality_strong("5000");
        let ai = echo();
        let out = block_on(generate(&repo, &ai, NOW)).unwrap();
        assert!(matches!(out, Outcome::Saved { .. }), "{out:?}");
        let seen = ai.seen.borrow();
        assert_eq!(seen.len(), RERANK_POOL);
        assert!(
            seen.iter()
                .all(|c| quality_score(&c.stock).total() >= MIN_AI_QUALITY_SCORE),
            "評価点6未満がAIに渡った: {:?}",
            seen.iter()
                .map(|c| (c.stock.code.clone(), quality_score(&c.stock).total()))
                .collect::<Vec<_>>()
        );
        assert!(
            !seen.iter().any(|c| c.stock.code == "5000"),
            "評価点5の銘柄がAIに渡った"
        );
        let saved = repo.saved.borrow();
        assert_eq!(saved.len(), 1);
        assert!(
            saved[0].2.iter().all(|p| {
                let stock = repo.rows.iter().find(|r| r.code == p.code).unwrap();
                quality_score(stock).total() >= MIN_AI_QUALITY_SCORE
            }),
            "保存された候補に6未満が混ざった"
        );
        assert!(
            saved[0].2.iter().all(|p| p.code != "5000"),
            "評価点5の銘柄が保存された"
        );
        let snapshots = repo.snapshots.borrow();
        assert!(!snapshots.is_empty(), "beginが呼ばれていない");
        assert!(
            snapshots.iter().all(|codes| {
                codes.iter().all(|code| {
                    let stock = repo.rows.iter().find(|r| r.code == *code).unwrap();
                    quality_score(stock).total() >= MIN_AI_QUALITY_SCORE
                })
            }),
            "保存した入力に6未満が混ざった: {:?}",
            snapshots.iter().map(|c| c.join(",")).collect::<Vec<_>>()
        );
        assert!(
            snapshots.iter().flatten().all(|code| code != "5000"),
            "評価点5の銘柄が保存された"
        );
    }

    #[test]
    fn saves_with_exactly_one_candidate_meeting_the_quality_floor() {
        let mut repo = fake(run("succeeded", NOW - 3600), 6);
        // 5本を評価点6未満に下げる。公開件数に下限はないので、6以上が1件だけでも生成して保存する
        for r in repo.rows.iter_mut().skip(1) {
            r.per = Some(15.0);
            r.financial_quality = None;
            r.profit_uptrend = None;
        }
        let ai = echo();
        let out = block_on(generate(&repo, &ai, NOW)).unwrap();
        assert!(matches!(out, Outcome::Saved { picks: 1, .. }), "{out:?}");
        assert_eq!(ai.seen.borrow().len(), 1, "母集団は1件");
        let saved = repo.saved.borrow();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].2.len(), MIN_PICKS);
    }

    #[test]
    fn financial_unavailable_bank_and_unknown_sector_rank_first_but_are_excluded() {
        let mut repo = fake(run("succeeded", NOW - 3600), 30);
        for (i, sector) in [(0usize, Some("銀行業")), (1usize, None)] {
            let r = &mut repo.rows[i];
            r.sector33 = sector.map(str::to_owned);
            r.per = Some(15.0);
            r.financial_quality = None;
            r.profit_uptrend = None;
        }
        let ai = echo();
        let out = block_on(generate(&repo, &ai, NOW)).unwrap();
        assert!(matches!(out, Outcome::Saved { .. }), "{out:?}");
        assert!(
            ai.seen
                .borrow()
                .iter()
                .all(|c| c.stock.code != "5000" && c.stock.code != "5001"),
            "金融情報なしの銀行/業種不明がAIに渡った"
        );
        let saved = repo.saved.borrow();
        assert!(
            saved[0]
                .2
                .iter()
                .all(|p| p.code != "5000" && p.code != "5001"),
            "金融情報なしの銀行/業種不明が保存された"
        );
    }

    #[test]
    fn skips_when_no_candidate_meets_the_quality_floor() {
        let mut repo = fake(run("succeeded", NOW - 3600), 6);
        // 全件を評価点6未満に下げる。6以上が0件なら生成しない
        for r in repo.rows.iter_mut() {
            r.per = Some(15.0);
            r.financial_quality = None;
            r.profit_uptrend = None;
        }
        let ai = echo();
        let out = block_on(generate(&repo, &ai, NOW)).unwrap();
        assert!(matches!(out, Outcome::Skipped(_)), "{out:?}");
        assert!(ai.seen.borrow().is_empty(), "AIを呼ぶ前に止める");
        assert!(repo.attempts.borrow().is_empty(), "beginも呼ばない");
        assert!(repo.saved.borrow().is_empty());
    }

    #[test]
    fn candidates_without_a_raise_basis_are_not_in_the_pool() {
        // 増配の根拠がない銘柄は候補にしない。5000 だけ根拠をなくす
        let mut repo = fake(run("succeeded", NOW - 3600), 30);
        repo.rows[0].consecutive_increases = None;
        // 年平均増配率だけ高くても根拠にはならない
        repo.rows[1].consecutive_increases = None;
        repo.rows[1].dividend_growth = Some(0.3);
        let ai = echo();
        let out = block_on(generate(&repo, &ai, NOW)).unwrap();
        assert!(matches!(out, Outcome::Saved { .. }), "{out:?}");
        assert!(
            ai.seen
                .borrow()
                .iter()
                .all(|c| c.stock.code != "5000" && c.stock.code != "5001"),
            "増配の根拠がない銘柄がAIに渡った"
        );
        let saved = repo.saved.borrow();
        assert!(
            saved[0]
                .2
                .iter()
                .all(|p| p.code != "5000" && p.code != "5001"),
            "増配の根拠がない銘柄が保存された"
        );
    }

    #[test]
    fn skips_when_batch_failed_or_old_or_done() {
        let skipped = |repo: &Fake| {
            matches!(
                block_on(generate(repo, &echo(), NOW)).unwrap(),
                Outcome::Skipped(_)
            )
        };
        assert!(skipped(&fake(None, 30)));
        assert!(skipped(&fake(run("failed", NOW - 3600), 30)));
        assert!(skipped(&fake(run("partial", NOW - 3600), 30)));
        assert!(
            skipped(&fake(run("succeeded", NOW - 86_400), 30)),
            "前日のバッチ"
        );
        let mut done = fake(run("succeeded", NOW - 3600), 30);
        done.existing.push("2026-10-21".into());
        assert!(skipped(&done), "同じ日の結果がある");
        assert!(skipped(&fake(run("succeeded", NOW - 3600), 0)), "候補なし");
    }

    #[test]
    fn delayed_schedule_after_midnight_uses_previous_days_batch() {
        // NOW は 21:00 JST。バッチが 23:50 に終わり、レコメンドの起動が翌 00:30 にずれた
        let repo = fake(run("succeeded", NOW + 2 * 3600 + 50 * 60), 30);
        let outcome = block_on(generate(&repo, &echo(), NOW + 3 * 3600 + 30 * 60)).unwrap();
        assert!(!matches!(outcome, Outcome::Skipped(_)), "{outcome:?}");
        assert_eq!(repo.saved.borrow().len(), 1);
    }

    #[test]
    fn broken_ai_answer_is_not_saved() {
        let repo = fake(run("succeeded", NOW - 3600), 30);
        let broken = EchoAi {
            broken: true,
            seen: RefCell::new(vec![]),
        };
        assert!(block_on(generate(&repo, &broken, NOW)).is_err());
        assert!(repo.saved.borrow().is_empty());

        // 有効な答えが1件もなければ保存しない
        let none = fake(run("succeeded", NOW - 3600), 6);
        let empty = FixedAi(vec![]);
        assert!(block_on(generate(&none, &empty, NOW)).is_err());
        assert!(none.saved.borrow().is_empty());
    }

    #[test]
    fn fewer_than_ten_valid_picks_are_saved_as_is() {
        // 10件は上限でノルマではない。AI が4件だけ選べば4件で公開する
        let few = fake(run("succeeded", NOW - 3600), 30);
        let short = FixedAi(
            ["5000", "5002", "5004", "5006"]
                .iter()
                .map(|code| RawPick {
                    code: (*code).into(),
                    reason: "r".into(),
                })
                .collect(),
        );
        let out = block_on(generate(&few, &short, NOW)).unwrap();
        assert!(matches!(out, Outcome::Saved { picks: 4, .. }), "{out:?}");
        assert_eq!(few.saved.borrow()[0].2.len(), 4);
    }

    #[test]
    fn ai_reranks_and_selects_within_the_rule_pool() {
        let repo = fake(run("succeeded", NOW - 3600), 30);
        let pick = |code: &str| RawPick {
            code: code.into(),
            reason: format!("{code} は割安"),
        };
        // AI は母集団（ルール上位20件。偶数コードがバリューで先に並ぶ）から選び・並べ替えて返す。
        // 母集団の最後尾 5009 を先頭に、ルール上位の 5000 は選ばない、候補外は捨てる
        let mut answer: Vec<RawPick> = vec![pick("5009")];
        answer.extend(
            [
                "5002", "5004", "5006", "5008", "5010", "5012", "5014", "5016",
            ]
            .iter()
            .map(|c| pick(c)),
        );
        answer.push(pick("9999"));
        let out = block_on(generate(&repo, &FixedAi(answer), NOW)).unwrap();
        assert_eq!(
            out,
            Outcome::Saved {
                date: "2026-10-21".into(),
                picks: 9,
                dropped: vec!["not a candidate: 9999".into()],
            }
        );
        let saved = repo.saved.borrow();
        assert_eq!(saved[0].2.len(), 9);
        assert_eq!(saved[0].2[0].rank, 1);
        assert_eq!(saved[0].2[0].code, "5009", "AI の返答順が公開順位");
        assert_eq!(saved[0].2[8].code, "5016");
        assert!(
            saved[0].2.iter().all(|p| p.code != "5000"),
            "AI が選ばなかったルール上位の銘柄は出ない"
        );
    }

    #[test]
    fn regenerate_replaces_the_day() {
        // 前日に終わったバッチでも、成功していれば作り直せる。その日の行は入れ替える
        let mut repo = fake(run("succeeded", NOW - 86_400), 30);
        repo.existing.push("2026-10-21".into());
        let out = block_on(regenerate(&repo, &echo(), NOW)).unwrap();
        assert!(matches!(out, Outcome::Saved { picks: 10, .. }), "{out:?}");
        assert_eq!(repo.saved_how.borrow()[0], (Source::Manual, true));

        // 何度でも作り直せる（押せるのは管理者だけ）
        assert!(matches!(
            block_on(regenerate(&repo, &echo(), NOW + 60)).unwrap(),
            Outcome::Saved { .. }
        ));
        assert_eq!(repo.saved.borrow().len(), 2);

        // バッチが走っている・失敗していれば作れない
        assert!(matches!(
            block_on(regenerate(
                &fake(run("running", NOW - 600), 30),
                &echo(),
                NOW
            ))
            .unwrap(),
            Outcome::Skipped(_)
        ));
    }

    #[test]
    fn interrupted_batch_is_not_reported_as_running_or_used_for_recommendations() {
        let repo = fake(run("running", NOW - 86_400), 30);
        for outcome in [
            block_on(regenerate(&repo, &echo(), NOW)).unwrap(),
            block_on(generate(&repo, &echo(), NOW)).unwrap(),
        ] {
            assert_eq!(
                outcome,
                Outcome::Skipped("batch interrupted; recompute indicators".into())
            );
        }
        assert!(repo.saved.borrow().is_empty());
    }

    #[test]
    fn candidates_ignore_non_stocks() {
        let mut etf = row("1306", 0.02, true);
        etf.kind = "etf".into();
        let mut stock = row("7203", 0.03, true);
        stock.consecutive_increases = Some(2);
        let c = candidates_of(&[etf, stock], &[]);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].code, "7203");
    }

    #[test]
    fn themed_stocks_come_first_and_reach_the_ai() {
        let mut repo = fake(run("succeeded", NOW - 3600), 30);
        // 5017 は奇数コード（バリューでない）で本来は後ろのほうだが、テーマに当たっているので同じ評価の先頭
        repo.themes = vec![
            ("5017".into(), "半導体".into()),
            ("5017".into(), "データセンター".into()),
        ];
        let ai = echo();
        block_on(generate(&repo, &ai, NOW)).unwrap();
        let seen = ai.seen.borrow();
        assert_eq!(seen[0].stock.code, "5017");
        assert_eq!(
            seen[0].themes,
            vec!["半導体".to_string(), "データセンター".to_string()]
        );
        assert!(seen[1].themes.is_empty());
    }
    #[test]
    fn invalid_answer_is_retained_without_publishing() {
        let repo = fake(run("succeeded", NOW - 3600), 30);
        let mut ai = echo();
        ai.broken = true;
        assert!(block_on(generate(&repo, &ai, NOW)).is_err());
        assert_eq!(repo.attempts.borrow().len(), 1);
        assert_eq!(&*repo.failures.borrow(), &[Some("broken-response".into())]);
        assert!(repo.saved.borrow().is_empty());
    }
}
