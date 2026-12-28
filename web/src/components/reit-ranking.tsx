import { RotateCcw } from "lucide-react";
import { useEffect, useState } from "react";
import { Chip, RangeField, Section } from "@/components/filter-ui";
import { ReitSectors } from "@/components/reit-rag";
import { ReitComparison, ScoreQuality, ScoreRun } from "@/components/reit-score";
import { Button } from "@/components/ui/button";
import { apiGet } from "@/lib/api";
import { useAuthState } from "@/lib/auth";
import { toApiNumber } from "@/lib/filters";
import {
  metricNumber,
  type Profile,
  profiles,
  type RankingsResponse,
  type ScoredReit,
  type ScoreResponse,
  scoreNumber,
  sectorLabel,
  sectors,
} from "@/lib/reit-scores";

const inputClass = "w-full rounded border bg-background px-2 py-1.5 text-sm";

/** ランキングの絞り込み。入力は人が読む単位（%）、API には小数で渡す */
export type RankingFilters = {
  sector: string;
  min_yield: string;
  max_floating_ratio: string;
  max_ltv: string;
  min_coverage: string;
  as_of: string;
};

const EMPTY_FILTERS: RankingFilters = {
  sector: "",
  min_yield: "",
  max_floating_ratio: "",
  max_ltv: "",
  min_coverage: "",
  as_of: "",
};

// [入力欄の状態キー, 表示名, 下限/上限の片側, 入力→API の換算（pct = % を小数へ）]
const THRESHOLDS = [
  ["min_yield", "確定12か月利回り", "min", "pct"],
  ["max_floating_ratio", "実質変動金利比率", "max", "pct"],
  ["max_ltv", "LTV", "max", "pct"],
  ["min_coverage", "データ充足率", "min", "times"],
] as const;

/** 条件 → API のクエリ。読めない入力は条件に入れない（欄は赤枠） */
export function rankingsParams(f: RankingFilters): URLSearchParams {
  const params = new URLSearchParams();
  if (f.sector) params.set("sector", f.sector);
  if (f.as_of) params.set("as_of", f.as_of);
  for (const [key, , , unit] of THRESHOLDS) {
    const api = toApiNumber(f[key], unit);
    if (api !== undefined) params.set(key, api);
  }
  return params;
}

const filledCount = (f: RankingFilters) =>
  THRESHOLDS.filter(([key]) => f[key].trim() !== "").length;

// 入力のたびに API を呼ばないよう、少し待ってから取りに行く
const DEBOUNCE_MS = 300;

export function ReitRanking() {
  const { getToken } = useAuthState();
  const [profile, setProfile] = useState<Profile>("total");
  const [filter, setFilter] = useState<RankingFilters>(EMPTY_FILTERS);
  const query = rankingsParams(filter).toString();
  const [data, setData] = useState<RankingsResponse | null>(null);
  const [rankError, setRankError] = useState(false);
  const [selected, setSelected] = useState<string[]>([]);
  const [comparison, setComparison] = useState<ScoreResponse<ScoredReit> | null>(null);
  const [comparisonError, setComparisonError] = useState(false);
  const [comparing, setComparing] = useState(false);

  useEffect(() => {
    const ac = new AbortController();
    const timer = window.setTimeout(() => {
      const params = new URLSearchParams(query);
      params.set("profile", profile);
      apiGet<RankingsResponse>(`/api/reits/rankings?${params}`, getToken, ac.signal)
        .then((v) => {
          if (!ac.signal.aborted) {
            setData(v);
            setRankError(false);
          }
        })
        .catch(() => {
          if (!ac.signal.aborted) {
            setRankError(true);
            setData(null);
          }
        });
    }, DEBOUNCE_MS);
    return () => {
      ac.abort();
      window.clearTimeout(timer);
    };
  }, [profile, query, getToken]);

  useEffect(() => {
    if (!comparing || !data?.run || selected.length === 0) return;
    const ac = new AbortController();
    const params = new URLSearchParams({ tickers: selected.join(","), run_id: data.run.run_id });
    apiGet<ScoreResponse<ScoredReit>>(`/api/reits/compare?${params}`, getToken, ac.signal)
      .then((v) => {
        if (!ac.signal.aborted) setComparison(v);
      })
      .catch(() => {
        if (!ac.signal.aborted) setComparisonError(true);
      });
    return () => ac.abort();
  }, [comparing, data?.run, getToken, selected]);

  function clearComparison() {
    setComparing(false);
    setComparison(null);
    setComparisonError(false);
  }

  // 条件を変えたら比較の表示を閉じる。基準日が変わると採点が別の版になるので選択も外す
  const set = (patch: Partial<RankingFilters>) => {
    if (patch.as_of !== undefined && patch.as_of !== filter.as_of) setSelected([]);
    setFilter((f) => ({ ...f, ...patch }));
    setData(null);
    setRankError(false);
    clearComparison();
  };

  return (
    <section className="space-y-4">
      <h2 className="text-xl font-semibold">J-REITランキング</h2>
      <p className="text-sm text-muted-foreground">
        上場J-REIT全体で採点し、選んだ評価軸の得点率で並べます。データ補完期間は充足率20%以上で価格・分配・開示が新しい銘柄の参考順位を表示します。
      </p>
      <ReitSectors onSelect={(sector) => set({ sector })} />
      <fieldset className="flex flex-wrap gap-2">
        <legend className="sr-only">評価軸</legend>
        {profiles.map(([key, label]) => (
          <Button
            key={key}
            size="sm"
            variant={profile === key ? "default" : "outline"}
            aria-pressed={profile === key}
            onClick={() => {
              if (profile !== key) {
                setData(null);
                setRankError(false);
                setProfile(key);
                clearComparison();
              }
            }}
          >
            {label}
          </Button>
        ))}
      </fieldset>
      <form
        className="flex flex-col gap-3 rounded-xl border p-3"
        aria-label="絞り込み"
        onSubmit={(e) => e.preventDefault()}
      >
        <div className="flex items-center justify-between">
          <h3 className="text-sm">絞り込み</h3>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() => {
              setSelected([]);
              setFilter(EMPTY_FILTERS);
              setData(null);
              setRankError(false);
              clearComparison();
            }}
          >
            <RotateCcw aria-hidden />
            リセット
          </Button>
        </div>
        <Section title="用途" count={filter.sector ? 1 : 0} defaultOpen={filter.sector !== ""}>
          <div className="flex flex-wrap gap-1.5">
            <Chip on={filter.sector === ""} onToggle={() => set({ sector: "" })}>
              全用途
            </Chip>
            {sectors.map(([key, label]) => (
              <Chip
                key={key}
                on={filter.sector === key}
                onToggle={(on) => set({ sector: on ? key : "" })}
              >
                {label}
              </Chip>
            ))}
          </div>
        </Section>
        <Section title="数値条件" count={filledCount(filter)} defaultOpen={filledCount(filter) > 0}>
          {THRESHOLDS.map(([key, label, bound]) => (
            <RangeField
              key={key}
              label={label}
              unit="%"
              bound={bound}
              value={bound === "min" ? { min: filter[key] } : { max: filter[key] }}
              onChange={(_, v) => set({ [key]: v })}
            />
          ))}
        </Section>
        <Section title="評価基準日" count={filter.as_of ? 1 : 0} defaultOpen={filter.as_of !== ""}>
          <input
            className={inputClass}
            type="date"
            aria-label="評価基準日"
            value={filter.as_of}
            onChange={(e) => set({ as_of: e.target.value })}
          />
          <p className="text-xs text-muted-foreground">
            指定日までに公開された評価を表示します。空欄は最新です。
          </p>
        </Section>
      </form>
      {data?.run && <ScoreRun run={data.run} />}
      {!data && (
        <p role="status" className="text-sm">
          {rankError ? "ランキングを取得できませんでした。" : "読み込み中…"}
        </p>
      )}
      {data?.status === "not_generated" && (
        <p className="text-sm">指定日までに公開された定量評価はありません。</p>
      )}
      {data?.status === "ready" && (
        <>
          <p className="text-sm text-muted-foreground">
            重視する評価：{profiles.find(([key]) => key === data.profile)?.[1]}。
            同点は丸め前の得点、充足率、証券コード順で決めます。参考順位は採点項目が銘柄ごとに異なることがあるため、充足率と根拠も確認してください。
          </p>
          {data.items.length > 0 &&
            data.items.every((r) => (r.reference_rank ?? r.rank) == null) && (
              <p className="rounded border bg-muted/30 px-3 py-2 text-sm">
                この条件で参考順位が付く銘柄はありません。価格・分配・開示が古い銘柄は対象外です。数値・根拠は銘柄詳細で確認できます。
              </p>
            )}
          <div className="flex flex-wrap items-center gap-3">
            <Button
              size="sm"
              type="button"
              disabled={!selected.length || comparing}
              onClick={() => {
                setComparisonError(false);
                setComparing(true);
              }}
            >
              比較する ({selected.length}/5)
            </Button>
            {!!selected.length && (
              <Button
                size="sm"
                type="button"
                variant="ghost"
                onClick={() => {
                  setSelected([]);
                  clearComparison();
                }}
              >
                選択を解除
              </Button>
            )}
            {selected.length > 0 && (
              <span className="text-xs text-muted-foreground">選択中：{selected.join("、")}</span>
            )}
          </div>
          {comparisonError && (
            <p role="alert" className="text-sm">
              比較を取得できませんでした。{" "}
              <button type="button" className="underline" onClick={clearComparison}>
                閉じる
              </button>
            </p>
          )}
          {comparing && !comparisonError && !comparison && (
            <p role="status" className="text-sm">
              比較を読み込み中…
            </p>
          )}
          {comparison?.items.length ? <ReitComparison rows={comparison.items} /> : null}
          {data.items.length === 0 ? (
            <p className="text-sm">条件に合う銘柄はありません。</p>
          ) : (
            <div className="overflow-x-auto rounded border">
              <table className="w-full min-w-max text-left text-sm">
                <thead className="bg-muted/50">
                  <tr>
                    {[
                      "比較",
                      "全体 / 用途順位（参考）",
                      "銘柄 / 用途",
                      "株価",
                      "確定12か月利回り",
                      "予想年利回り",
                      ...(profile === "total" ? [] : ["評価軸の得点率"]),
                      "総合点",
                      "データ充足率",
                      "財務警告・主な理由",
                    ].map((label) => (
                      <th key={label} scope="col" className="px-2 py-2">
                        {label}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {data.items.map((r) => (
                    <tr key={r.ticker} className="border-t align-top">
                      <td className="px-2 py-2">
                        <input
                          type="checkbox"
                          aria-label={`${r.ticker}を比較に追加`}
                          checked={selected.includes(r.ticker)}
                          disabled={selected.length >= 5 && !selected.includes(r.ticker)}
                          onChange={(e) => {
                            const checked = e.target.checked;
                            clearComparison();
                            setSelected((old) =>
                              checked ? [...old, r.ticker] : old.filter((c) => c !== r.ticker),
                            );
                          }}
                        />
                      </td>
                      <td className="px-2 py-2 tabular-nums">
                        {r.reference_rank ?? r.rank ?? "—"} /{" "}
                        {r.reference_sector_rank ?? r.sector_rank ?? "—"}
                      </td>
                      <th scope="row" className="px-2 py-2 font-medium">
                        <a
                          href={`/stocks/${r.ticker}?${new URLSearchParams({ reit_run: data.run?.run_id ?? "" })}#reit-score`}
                          className="underline"
                        >
                          {r.ticker} {r.name}
                        </a>
                        <div className="text-xs text-muted-foreground">{sectorLabel(r.sector)}</div>
                      </th>
                      <td className="px-2 py-2 tabular-nums">
                        {metricNumber(r.price, "JPY/unit")}
                      </td>
                      <td className="px-2 py-2 tabular-nums">
                        {metricNumber(r.actual_yield, "ratio")}
                      </td>
                      <td className="px-2 py-2 tabular-nums">
                        {r.forecast.status === "partial" ? (
                          <span title="12か月分の会社予想がそろっていません">部分予想</span>
                        ) : (
                          metricNumber(r.forecast_yield, "ratio")
                        )}
                      </td>
                      {profile !== "total" && (
                        <td className="px-2 py-2 tabular-nums">
                          {r.profile_score == null ? "—" : `${scoreNumber(r.profile_score)}%`}
                        </td>
                      )}
                      <td className="px-2 py-2 tabular-nums">{scoreNumber(r.total_score)}</td>
                      <td className="px-2 py-2">
                        <ScoreQuality summary={r} />
                      </td>
                      <td className="max-w-56 px-2 py-2 text-xs">
                        {r.risks.length > 0 && (
                          <p className="font-medium text-destructive">
                            {r.risks.map((v) => v.message).join("、")}
                          </p>
                        )}
                        {r.positives.map((v) => v.label).join("、") || "—"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
    </section>
  );
}
