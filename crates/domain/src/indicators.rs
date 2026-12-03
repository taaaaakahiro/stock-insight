use crate::model::*;

/// 一覧に出す最新指標（1銘柄1行）
#[derive(Debug, Clone, PartialEq)]
pub struct Indicators {
    pub price: f64,
    pub price_date: Date,
    /// 利回りの計算に使った年間配当（会社予想、なければ実績。開示がなければ 0）
    pub dividend_ttm: f64,
    pub dividend_total: Option<f64>,
    pub dividend_special: Option<f64>,
    pub dividend_commemorative: Option<f64>,
    pub dividend_source: Option<String>,
    pub dividend_yield: Option<f64>,
    /// 配当利回りが取れる期間（最大10年）のどこにいるか（0.0〜1.0。高いほど割安）
    pub yield_percentile: Option<f64>,
    pub pbr: Option<f64>,
    pub per: Option<f64>,
    pub payout_ratio: Option<f64>,
    /// 簡易DOE = 1株配当 ÷ BPS
    pub doe: Option<f64>,
    pub consecutive_increases: Option<u32>,
    /// 直近5期以内の年次1株配当の年平均増配率（CAGR。0.1 = 年10%増）。経過年数は期末日の差から求め、
    /// 2期以上の実績があり最古の期が正のときだけ。半期決算のREITは None
    pub dividend_growth: Option<f64>,
    /// 直近3か月の株価騰落率（分割調整後の終値。比較する終値が履歴になければ None）
    pub price_change_3m: Option<f64>,
    /// 1年高値からの下落率（分割調整後の終値。0以上で大きいほど高値から売られている）
    pub drop_from_high_1y: Option<f64>,
    pub operating_margin: Option<f64>,
    pub no_loss_years: Option<bool>,
    pub profit_uptrend: Option<bool>,
    pub valuation: Valuation,
    /// 直近5期すべてで配当がある（期数が足りなければ None）
    pub dividend_every_year: Option<bool>,
    /// 直近20四半期に赤字がない（判定できる四半期が足りなければ None）
    pub no_quarterly_loss: Option<bool>,
    /// バリュー株の目安（PBR 1倍以下 かつ PER 15倍以下）
    pub is_value: Option<bool>,
    /// 判定に使えた年次財務の期数
    pub data_years: u32,
    /// 売上高・営業利益の前年同期比（直近の期の累計。0.1 = 10% 増）。compute の後に analysis::yoy_growth で入れる
    pub sales_growth: Option<f64>,
    pub op_growth: Option<f64>,
    /// dividend_ttm が会社予想なら true、実績なら false、配当の開示がなければ None
    pub dividend_is_forecast: Option<bool>,
    /// 減配した、または減配の予想を出した（比べる配当がなければ None）
    pub dividend_cut: Option<bool>,
    /// 直近の四半期単独の営業利益・純利益の前年同期比、直近4四半期合計の営業利益の伸び、利益が一過性の疑い
    /// （analysis::latest_quarter）
    pub op_growth_q: Option<f64>,
    pub net_growth_q: Option<f64>,
    pub op_growth_ttm: Option<f64>,
    pub profit_one_off: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Valuation {
    Cheap,
    Neutral,
    Expensive,
    Unknown,
}

impl Valuation {
    pub fn as_str(self) -> &'static str {
        match self {
            Valuation::Cheap => "cheap",
            Valuation::Neutral => "neutral",
            Valuation::Expensive => "expensive",
            Valuation::Unknown => "unknown",
        }
    }
}

pub const CHEAP_PERCENTILE: f64 = 0.8;
pub const EXPENSIVE_PERCENTILE: f64 = 0.2;
const MIN_HISTORY_SAMPLES: usize = 52;
/// 利回りの過去比に使う期間（J-Quants Light で取れる5年）。終値の履歴はこれ以上の期間を持つ（price_history::KEEP_DAYS）
pub const HISTORY_DAYS: i64 = 5 * 366;
/// 配当の継続・通期赤字の判定に使う期数
pub const ANALYSIS_YEARS: usize = 5;
/// 四半期の赤字判定に使う四半期数と、判定に最低限必要な四半期数
pub const ANALYSIS_QUARTERS: usize = 20;
const MIN_KNOWN_QUARTERS: usize = 4;

#[derive(Debug, PartialEq, Eq)]
pub enum IndicatorError {
    NoPrice,
}

/// 指定日に有効な年間配当（その日までに開示された最新のもの）。まだ開示がなければ None
pub fn dividend_at(divs: &[Dividend], date: Date) -> Option<Dividend> {
    divs.iter()
        .filter(|d| d.effective <= date)
        .max_by_key(|d| d.effective)
        .cloned()
        .map(|mut d| {
            if d.breakdown
                .as_ref()
                .and_then(|b| b.known_since)
                .is_some_and(|known| known > date)
            {
                d.breakdown = None;
            }
            d
        })
}

pub fn annual_dividend_at(divs: &[Dividend], date: Date) -> Option<f64> {
    dividend_at(divs, date).and_then(|d| d.yield_amount())
}

fn market_dividend_at(market: &MarketData, date: Date) -> Option<Dividend> {
    match &market.reit_distributions {
        Some(history) => history.at(date),
        None => dividend_at(&market.dividends, date),
    }
}

/// 週1点（5営業日ごと）の過去の配当利回りを、日付付きで新しい順に並べる（詳細ページのグラフ用）。
/// その時点で開示済みの年間配当 ÷ その日の終値（両方の分割基準をそろえる）
pub fn yield_series(market: &MarketData) -> Vec<(Date, f64)> {
    let Some(last) = market.bars.last() else {
        return vec![];
    };
    let start = last.date.to_days() - HISTORY_DAYS;
    market
        .bars
        .iter()
        .filter(|b| b.date.to_days() >= start)
        .rev()
        .step_by(5)
        .filter(|b| b.close > 0.0)
        .filter_map(|b| {
            market_dividend_at(market, b.date)
                .and_then(|d| d.yield_amount())
                .map(|d| (b.date, d / b.close))
        })
        .collect()
}

/// 利回りの値だけ（パーセンタイルの計算用）
pub fn yield_history(market: &MarketData) -> Vec<f64> {
    yield_series(market).into_iter().map(|(_, y)| y).collect()
}

/// current が samples の中で下から何割の位置か（0.0〜1.0）
pub fn percentile_rank(samples: &[f64], current: f64) -> Option<f64> {
    if samples.len() < MIN_HISTORY_SAMPLES {
        return None;
    }
    // 同じ値は半分だけ数える（中央順位）。利回りが変わらない期間が長くても、端に寄らない
    let below = samples.iter().filter(|&&s| s < current).count() as f64;
    let equal = samples.iter().filter(|&&s| s == current).count() as f64;
    Some((below + equal / 2.0) / samples.len() as f64)
}

/// 新しい順に並んだ値の連続増加回数
pub fn consecutive_increases(newest_first: &[f64]) -> u32 {
    newest_first.windows(2).take_while(|w| w[0] > w[1]).count() as u32
}

/// 年平均増配率（CAGR）。(期末日, 年次DPS) を新しい順に並べた列から、
/// 最古と最新の期末日の差を経過年数として (最新/最古)^(1/経過年数) - 1。
/// 2期以上あり最古の期が正のときだけ（無配の期からは率が計算できない）
pub fn dividend_cagr(newest_first: &[(Date, f64)]) -> Option<f64> {
    let n = newest_first.len();
    if n < 2 {
        return None;
    }
    let ((newest_end, newest), (oldest_end, oldest)) = (newest_first[0], newest_first[n - 1]);
    if oldest <= 0.0 || !newest.is_finite() || !oldest.is_finite() {
        return None;
    }
    // 四半期単位に丸めて、うるう年や期末日のずれの端数を吸収する
    let years = ((newest_end.to_days() - oldest_end.to_days()) as f64 / 365.25 * 4.0).round() / 4.0;
    if years <= 0.0 {
        return None;
    }
    Some((newest / oldest).powf(1.0 / years) - 1.0)
}

/// 分割の調整で出る端数を同じ額とみなす幅（相対）
const SAME_DIVIDEND_EPS: f64 = 1e-6;

/// 減配か。直近の実績が前期の実績より少ないか、会社予想が直近の実績より少なければ true。
/// 据え置きは減配に含めない。どちらも比べられなければ None
pub fn dividend_cut(actual_newest_first: &[f64], forecast: Option<f64>) -> Option<bool> {
    let less = |a: f64, b: f64| a < b * (1.0 - SAME_DIVIDEND_EPS);
    let latest = actual_newest_first.first().copied();
    let by_actual = latest
        .zip(actual_newest_first.get(1).copied())
        .map(|(l, p)| less(l, p));
    let by_forecast = forecast.zip(latest).map(|(f, l)| less(f, l));
    match (by_actual, by_forecast) {
        (None, None) => None,
        (a, f) => Some(a == Some(true) || f == Some(true)),
    }
}

/// nか月前の同日。その月に同日がなければその月の最終日（3/31 の1か月前は2月末）
fn months_ago(date: Date, months: u32) -> Date {
    let m0 = date.m as i32 - 1 - months as i32;
    let y = date.y + m0.div_euclid(12);
    let m = (m0.rem_euclid(12) + 1) as u32;
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let last_day = (Date::new(ny, nm, 1).to_days() - Date::new(y, m, 1).to_days()) as u32;
    Date::new(y, m, date.d.min(last_day))
}

/// 直近3か月の株価騰落率。最新終値 ÷ 価格日の3か月前の同日（なければその月の最終日）以前で
/// いちばん新しい終値 − 1。比較する終値が履歴になければ None（上場3か月未満など）
pub fn price_change_3m(bars: &[PriceBar]) -> Option<f64> {
    let last = bars.last()?;
    let base = bars
        .iter()
        .rev()
        .find(|b| b.date <= months_ago(last.date, 3))?;
    if last.close <= 0.0 || base.close <= 0.0 {
        return None;
    }
    Some(last.close / base.close - 1.0)
}

/// 1年高値からの下落率。1 − 最新終値 ÷ 価格日の1年前の同日（なければその月の最終日）以降の最高終値。
/// 履歴が1年に満たないときはある期間だけで出す。0以上で大きいほど高値から売られている
pub fn drop_from_high_1y(bars: &[PriceBar]) -> Option<f64> {
    let last = bars.last()?;
    let since = months_ago(last.date, 12);
    let high = bars
        .iter()
        .filter(|b| b.date >= since)
        .map(|b| b.close)
        .fold(f64::NEG_INFINITY, f64::max);
    if !high.is_finite() || high <= 0.0 {
        return None;
    }
    Some(1.0 - last.close / high)
}

/// 最小二乗法の傾きが正か（古い順に並べ替えて計算）
pub fn is_uptrend(newest_first: &[f64]) -> Option<bool> {
    if newest_first.len() < 3 {
        return None;
    }
    let ys: Vec<f64> = newest_first.iter().rev().copied().collect();
    let n = ys.len() as f64;
    let mx = (n - 1.0) / 2.0;
    let my = ys.iter().sum::<f64>() / n;
    let (mut num, mut den) = (0.0, 0.0);
    for (i, y) in ys.iter().enumerate() {
        let dx = i as f64 - mx;
        num += dx * (y - my);
        den += dx * dx;
    }
    Some(num / den > 0.0)
}

/// 会社予想の配当で見た DOE。配当利回り × PBR（= 1株配当 ÷ 株価 × 株価 ÷ BPS）。
/// 株価と BPS の分割の基準は PBR でそろっているので、配当と同じ基準の BPS で割ったことになる
pub fn doe_from_yield(dividend_yield: Option<f64>, pbr: Option<f64>) -> Option<f64> {
    match (dividend_yield, pbr) {
        (Some(y), Some(p)) if y >= 0.0 && p > 0.0 => Some(y * p),
        _ => None,
    }
}

/// 会社予想の配当で見た配当性向。配当利回り × PER（= 1株配当 ÷ 株価 × 株価 ÷ EPS）。
/// PER は黒字（EPS > 0）のときだけ出ているので、赤字の年は None
pub fn payout_from_yield(dividend_yield: Option<f64>, per: Option<f64>) -> Option<f64> {
    match (dividend_yield, per) {
        (Some(y), Some(p)) if y >= 0.0 && p > 0.0 => Some(y * p),
        _ => None,
    }
}

fn ratio(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) if b > 0.0 => Some(a / b),
        _ => None,
    }
}

pub fn compute(
    market: &MarketData,
    fin: Option<&FinancialData>,
    quarters: &[crate::analysis::QuarterResult],
) -> Result<Indicators, IndicatorError> {
    let last = *market.bars.last().ok_or(IndicatorError::NoPrice)?;
    let price = last.close;
    let current = market_dividend_at(market, last.date);
    let annual = current.as_ref().and_then(|d| d.yield_amount());
    let ttm = annual.unwrap_or(0.0);
    let dividend_yield = annual.filter(|_| price > 0.0).map(|d| d / price);
    let yield_percentile = dividend_yield.and_then(|y| percentile_rank(&yield_history(market), y));

    let years: &[AnnualFinancial] = fin.map(|f| f.years.as_slice()).unwrap_or(&[]);
    let latest = years.first();
    let eps = latest.and_then(|y| y.eps);
    let bps = latest.and_then(|y| y.bps);
    let dps = latest.and_then(|y| y.dps);

    let dps_series: Vec<f64> = years.iter().map_while(|y| y.dps).collect();
    let dps_dated: Vec<(Date, f64)> = years
        .iter()
        .map_while(|y| y.period_end.zip(y.dps))
        .take(ANALYSIS_YEARS)
        .collect();
    let profit_series: Vec<f64> = years
        .iter()
        .map_while(|y| y.operating_income.or(y.ordinary_income))
        .collect();
    let incomes: Vec<f64> = years.iter().filter_map(|y| y.net_income).collect();

    let dps_all: Vec<Option<f64>> = years.iter().take(ANALYSIS_YEARS).map(|y| y.dps).collect();
    let pbr = ratio(Some(price), bps);
    let per = ratio(Some(price), eps);

    let latest_q = crate::analysis::latest_quarter(quarters);
    let valuation = match yield_percentile {
        Some(p) if p >= CHEAP_PERCENTILE => Valuation::Cheap,
        Some(p) if p <= EXPENSIVE_PERCENTILE => Valuation::Expensive,
        Some(_) => Valuation::Neutral,
        None => Valuation::Unknown,
    };

    Ok(Indicators {
        price,
        price_date: last.date,
        dividend_ttm: ttm,
        dividend_total: current.as_ref().map(|d| d.annual),
        dividend_special: current
            .as_ref()
            .and_then(|d| d.breakdown.as_ref())
            .map(|b| b.special)
            .or_else(|| current.as_ref().filter(|d| d.annual == 0.0).map(|_| 0.0)),
        dividend_commemorative: current
            .as_ref()
            .and_then(|d| d.breakdown.as_ref())
            .map(|b| b.commemorative)
            .or_else(|| current.as_ref().filter(|d| d.annual == 0.0).map(|_| 0.0)),
        dividend_source: current
            .as_ref()
            .and_then(|d| d.breakdown.as_ref())
            .map(|b| b.source.clone())
            .filter(|s| !s.is_empty()),
        dividend_yield,
        yield_percentile,
        pbr,
        per,
        payout_ratio: ratio(dps, eps),
        doe: ratio(dps, bps),
        consecutive_increases: (dps_series.len() >= 2).then(|| consecutive_increases(&dps_series)),
        // REITのDPS欄には半期分の分配金が入るため、年次の増配率は株式だけで計算する
        dividend_growth: market
            .reit_distributions
            .is_none()
            .then(|| dividend_cagr(&dps_dated))
            .flatten(),
        price_change_3m: price_change_3m(&market.bars),
        drop_from_high_1y: drop_from_high_1y(&market.bars),
        operating_margin: latest.and_then(|y| ratio(y.operating_income, y.net_sales)),
        no_loss_years: (!incomes.is_empty())
            .then(|| incomes.iter().all(|&v| v > 0.0) && profit_series.iter().all(|&v| v > 0.0)),
        profit_uptrend: is_uptrend(&profit_series),
        valuation,
        dividend_every_year: crate::analysis::dividend_every_year(&dps_all, ANALYSIS_YEARS),
        no_quarterly_loss: crate::analysis::no_quarterly_loss(
            quarters,
            ANALYSIS_QUARTERS,
            MIN_KNOWN_QUARTERS,
        ),
        is_value: crate::analysis::is_value(pbr, per),
        data_years: years.len().min(ANALYSIS_YEARS) as u32,
        sales_growth: None,
        op_growth: None,
        dividend_is_forecast: current.as_ref().map(|d| d.forecast),
        dividend_cut: dividend_cut(
            &dps_series,
            // REIT の年換算予想と1決算期の実績は比較しない。
            current
                .filter(|d| d.forecast && market.reit_distributions.is_none())
                .map(|d| d.annual),
        ),
        op_growth_q: latest_q.op_growth,
        net_growth_q: latest_q.net_growth,
        op_growth_ttm: latest_q.op_growth_ttm,
        profit_one_off: latest_q.one_off,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doe_from_yield_is_yield_times_pbr() {
        // 配当 60円・株価 2,000円・BPS 1,600円 → 利回り 3%・PBR 1.25倍・DOE 3.75%
        let doe = doe_from_yield(Some(0.03), Some(1.25)).unwrap();
        assert!((doe - 0.0375).abs() < 1e-12);
        assert_eq!(doe_from_yield(Some(0.03), None), None);
        assert_eq!(
            doe_from_yield(Some(0.03), Some(0.0)),
            None,
            "BPS がない・債務超過"
        );
        assert_eq!(doe_from_yield(None, Some(1.0)), None);
    }

    #[test]
    fn payout_from_yield_is_yield_times_per() {
        // 配当 60円・株価 2,000円・EPS 200円 → 利回り 3%・PER 10倍・配当性向 30%
        let payout = payout_from_yield(Some(0.03), Some(10.0)).unwrap();
        assert!((payout - 0.3).abs() < 1e-12);
        assert_eq!(
            payout_from_yield(Some(0.03), None),
            None,
            "赤字なら PER がない"
        );
        assert_eq!(payout_from_yield(None, Some(10.0)), None);
    }
    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    #[test]
    fn date_roundtrip() {
        for s in ["1970-01-01", "2000-02-29", "2026-10-21", "2024-12-31"] {
            let x = d(s);
            assert_eq!(Date::from_days(x.to_days()), x);
            assert_eq!(x.to_string(), s);
        }
        assert_eq!(d("1970-01-02").to_days(), 1);
        let midnight_utc = d("2026-10-20").to_days() * 86_400;
        // 06:30 UTC = 15:30 JST（同日）、16:00 UTC = 翌01:00 JST
        assert_eq!(
            Date::from_unix_jst(midnight_utc + 6 * 3600 + 1800).to_string(),
            "2026-10-20"
        );
        assert_eq!(
            Date::from_unix_jst(midnight_utc + 16 * 3600).to_string(),
            "2026-10-21"
        );
    }

    #[test]
    fn annual_dividend_uses_the_latest_disclosure() {
        let divs = [
            Dividend {
                breakdown: Some(Default::default()),
                effective: d("2025-05-10"),
                annual: 40.0,
                forecast: false,
            },
            Dividend {
                breakdown: Some(Default::default()),
                effective: d("2026-05-12"),
                annual: 44.0,
                forecast: false,
            },
        ];
        assert_eq!(annual_dividend_at(&divs, d("2025-05-09")), None);
        assert_eq!(annual_dividend_at(&divs, d("2025-12-31")), Some(40.0));
        assert_eq!(annual_dividend_at(&divs, d("2026-05-12")), Some(44.0));
    }

    #[test]
    fn dividend_cagr_uses_actual_elapsed_years() {
        let p = |end: &str, dps: f64| (d(end), dps);
        // 36 → 44円で期末日の差が1年なら年 +22.2%
        assert!(
            (dividend_cagr(&[p("2026-03-31", 44.0), p("2025-03-31", 36.0)]).unwrap()
                - (44.0 / 36.0 - 1.0))
                .abs()
                < 1e-12
        );
        // 25 → 30 → 40円の3期（2年）なら √(40/25) - 1 ≈ 26.5%
        assert!(
            (dividend_cagr(&[
                p("2026-03-31", 40.0),
                p("2025-03-31", 30.0),
                p("2024-03-31", 25.0),
            ])
            .unwrap()
                - ((40.0_f64 / 25.0).sqrt() - 1.0))
                .abs()
                < 1e-12
        );
        // 2025年3月期の行がなくても、期末日の差の2年で年率化する
        assert!(
            (dividend_cagr(&[p("2026-03-31", 121.0), p("2024-03-31", 100.0)]).unwrap()
                - ((121.0_f64 / 100.0).sqrt() - 1.0))
                .abs()
                < 1e-9
        );
        assert_eq!(dividend_cagr(&[p("2026-03-31", 30.0)]), None, "1期だけ");
        assert_eq!(dividend_cagr(&[]), None);
        assert_eq!(
            dividend_cagr(&[p("2026-03-31", 30.0), p("2025-03-31", 0.0)]),
            None,
            "最古の期が無配"
        );
        assert_eq!(
            dividend_cagr(&[p("2026-03-31", 30.0), p("2025-03-31", 25.0)]),
            Some(30.0 / 25.0 - 1.0),
            "減配でも率は出る"
        );
    }

    #[test]
    fn months_ago_clamps_to_month_end() {
        assert_eq!(months_ago(d("2026-07-15"), 3), d("2026-04-15"));
        assert_eq!(months_ago(d("2026-03-31"), 1), d("2026-02-28"));
        assert_eq!(months_ago(d("2024-03-31"), 1), d("2024-02-29"), "うるう年");
        assert_eq!(
            months_ago(d("2026-01-31"), 2),
            d("2025-11-30"),
            "年をまたぐ"
        );
        assert_eq!(months_ago(d("2026-05-31"), 3), d("2026-02-28"));
    }

    #[test]
    fn price_change_uses_newest_close_before_3_months_ago() {
        let bar = |s: &str, close: f64| PriceBar { date: d(s), close };
        // 価格日は 7/20。4/20 は休場なので 4/19 の終値と比べる
        let bars = vec![
            bar("2026-04-10", 100.0),
            bar("2026-04-19", 110.0),
            bar("2026-07-20", 121.0),
        ];
        assert_eq!(price_change_3m(&bars), Some(121.0 / 110.0 - 1.0));
        assert_eq!(
            price_change_3m(&bars[2..]),
            None,
            "比較する終値が履歴にない（上場3か月未満）"
        );
        assert_eq!(price_change_3m(&[]), None);
    }

    #[test]
    fn drop_from_high_uses_highest_close_in_1y_window() {
        let bar = |s: &str, close: f64| PriceBar { date: d(s), close };
        let bars = vec![
            bar("2024-10-30", 150.0), // 窓（2025-10-20 以降）より前の高値は見ない
            bar("2026-01-10", 140.0),
            bar("2026-07-01", 100.0),
            bar("2026-10-20", 105.0),
        ];
        assert_eq!(drop_from_high_1y(&bars), Some(1.0 - 105.0 / 140.0));
        assert_eq!(
            drop_from_high_1y(&bars[2..]),
            Some(0.0),
            "履歴が1年に満たなくてもある期間だけで出す（最新が高値なら0）"
        );
        assert_eq!(drop_from_high_1y(&[]), None);
    }

    #[test]
    fn increases_and_trend() {
        assert_eq!(consecutive_increases(&[30.0, 28.0, 25.0, 25.0, 20.0]), 2);
        assert_eq!(consecutive_increases(&[30.0]), 0);
        assert_eq!(is_uptrend(&[5.0, 4.0, 3.0]), Some(true));
        assert_eq!(is_uptrend(&[3.0, 4.0, 5.0]), Some(false));
        assert_eq!(is_uptrend(&[1.0, 2.0]), None);
    }

    #[test]
    fn dividend_cut_by_actual_or_forecast() {
        assert_eq!(dividend_cut(&[25.0, 30.0], None), Some(true), "実績で減配");
        assert_eq!(
            dividend_cut(&[30.0, 30.0], None),
            Some(false),
            "据え置きは減配ではない"
        );
        assert_eq!(
            dividend_cut(&[30.0, 28.0], Some(26.0)),
            Some(true),
            "減配予想"
        );
        assert_eq!(dividend_cut(&[30.0, 28.0], Some(30.0)), Some(false));
        assert_eq!(
            dividend_cut(&[25.0, 30.0], Some(30.0)),
            Some(true),
            "直近の減配は予想が戻っても出す"
        );
        assert_eq!(dividend_cut(&[30.0], Some(0.0)), Some(true), "無配予想");
        assert_eq!(
            dividend_cut(&[30.0 / 3.0, 10.0], None),
            Some(false),
            "分割の調整の端数は減配にしない"
        );
        assert_eq!(dividend_cut(&[30.0], None), None);
        assert_eq!(dividend_cut(&[], Some(30.0)), None);
    }

    #[test]
    fn percentile_needs_history() {
        assert_eq!(percentile_rank(&[0.03; 10], 0.03), None);
        let s: Vec<f64> = (1..=100).map(|i| i as f64 / 1000.0).collect();
        assert_eq!(percentile_rank(&s, 0.08), Some(0.795));
        // ずっと同じ値なら真ん中
        assert_eq!(percentile_rank(&[0.03; 60], 0.03), Some(0.5));
    }

    #[test]
    fn compute_full() {
        // 3年分の平日終値（1000円→900円に下落）と年2回の配当
        let start = d("2023-10-02");
        let mut bars = vec![];
        let mut day = start;
        let mut i = 0;
        while day <= d("2026-10-20") {
            let wd = (day.to_days() + 4).rem_euclid(7); // 0=日曜
            if (1..=5).contains(&wd) {
                bars.push(PriceBar {
                    date: day,
                    close: 1000.0 - i as f64 * 0.13,
                });
                i += 1;
            }
            day = day.add_days(1);
        }
        // 年間配当: 2024年5月に32円、2025年5月に40円、2026年5月に44円と開示
        let dividends = vec![
            Dividend {
                breakdown: Some(Default::default()),
                effective: d("2024-05-10"),
                annual: 32.0,
                forecast: false,
            },
            Dividend {
                breakdown: Some(Default::default()),
                effective: d("2025-05-10"),
                annual: 40.0,
                forecast: false,
            },
            Dividend {
                breakdown: Some(Default::default()),
                effective: d("2026-05-12"),
                annual: 44.0,
                forecast: false,
            },
        ];
        let market = MarketData {
            bars,
            dividends,
            ..Default::default()
        };
        let fin = FinancialData {
            doc_id: "S100TEST".into(),
            submitted: Some(d("2026-06-20")),
            years: vec![
                AnnualFinancial {
                    period_end: Some(d("2026-03-31")),
                    net_sales: Some(1000.0),
                    operating_income: Some(120.0),
                    net_income: Some(80.0),
                    eps: Some(110.0),
                    bps: Some(1200.0),
                    dps: Some(44.0),
                    ..Default::default()
                },
                AnnualFinancial {
                    period_end: Some(d("2025-03-31")),
                    net_sales: Some(950.0),
                    operating_income: Some(110.0),
                    net_income: Some(70.0),
                    eps: Some(100.0),
                    bps: Some(1150.0),
                    dps: Some(40.0),
                    ..Default::default()
                },
                AnnualFinancial {
                    period_end: Some(d("2024-03-31")),
                    net_sales: Some(900.0),
                    operating_income: Some(100.0),
                    net_income: Some(60.0),
                    eps: Some(90.0),
                    bps: Some(1100.0),
                    dps: Some(36.0),
                    ..Default::default()
                },
            ],
        };
        let ind = compute(&market, Some(&fin), &[]).unwrap();
        // 最新の開示（2026年5月）の 44円を使う
        assert!((ind.dividend_ttm - 44.0).abs() < 1e-9);
        assert!((ind.payout_ratio.unwrap() - 0.4).abs() < 1e-9);
        assert!((ind.doe.unwrap() - 44.0 / 1200.0).abs() < 1e-9);
        assert_eq!(ind.consecutive_increases, Some(2));
        // 36 → 44円（3期）の年平均増配率は √(44/36) - 1
        assert!((ind.dividend_growth.unwrap() - ((44.0_f64 / 36.0).sqrt() - 1.0)).abs() < 1e-9);
        assert_eq!(ind.no_loss_years, Some(true));
        assert_eq!(ind.profit_uptrend, Some(true));
        assert!((ind.operating_margin.unwrap() - 0.12).abs() < 1e-9);
        // 株価が下がり配当が増えているので、利回りは過去の上位にいる
        assert_eq!(ind.valuation, Valuation::Cheap);
        assert_eq!(
            ind.dividend_every_year, None,
            "3期しかないので5年の判定はできない"
        );
        assert_eq!(ind.no_quarterly_loss, None);
        assert_eq!(ind.data_years, 3);
        // 株価 900 円前後、BPS 1200、EPS 110 → PBR 0.75、PER 8 でバリュー
        assert_eq!(ind.is_value, Some(true));
    }

    #[test]
    fn compute_without_price() {
        assert_eq!(
            compute(&MarketData::default(), None, &[]),
            Err(IndicatorError::NoPrice)
        );
    }

    #[test]
    fn reit_dividend_growth_is_none() {
        // REITのDPS欄は半期分の分配金。年次の増配率としては返さない
        let market = MarketData {
            bars: vec![PriceBar {
                date: d("2026-06-01"),
                close: 1000.0,
            }],
            reit_distributions: Some(Default::default()),
            ..Default::default()
        };
        let fin = FinancialData {
            doc_id: "S100REIT".into(),
            years: vec![
                AnnualFinancial {
                    period_end: Some(d("2026-05-31")),
                    dps: Some(2750.0),
                    ..Default::default()
                },
                AnnualFinancial {
                    period_end: Some(d("2025-11-30")),
                    dps: Some(2500.0),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let ind = compute(&market, Some(&fin), &[]).unwrap();
        assert_eq!(ind.dividend_growth, None);
    }
}
