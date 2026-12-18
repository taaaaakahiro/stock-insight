import { RotateCcw } from "lucide-react";
import { useId } from "react";
import { Chip, ChipGroup, RangeField, Section } from "@/components/filter-ui";
import { InfoTip } from "@/components/info-tip";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  DEFAULT_FILTERS,
  type Filters,
  FLAGS,
  MARKETS,
  type MetricKey,
  metricGroupsFor,
  metricLabel,
  metricsFor,
  metricTip,
  SECTORS33,
  SIZE_TIP,
  SIZES,
  UNIT_SUFFIX,
  type Valuation,
  yieldPercentileTip,
} from "@/lib/filters";

type Props = {
  value: Filters;
  onChange: (next: Filters) => void;
};

const ALL = "all";

function toggle(list: string[], item: string, on: boolean): string[] {
  return on ? [...new Set([...list, item])] : list.filter((x) => x !== item);
}

export function FilterPanel({ value, onChange }: Props) {
  // 条件を変えたら1ページ目に戻す
  const set = (patch: Partial<Filters>) => onChange({ ...value, ...patch, page: 1 });
  const setRange = (key: keyof Filters["ranges"], v: string) =>
    set({ ranges: { ...value.ranges, [key]: v } });
  const stock = value.kind === "stock";
  // スマホのシートと PC の横の欄で同時に描くことがあるので、id は重ならないようにする
  const valuationId = useId();
  const filled = (key: MetricKey) =>
    Boolean(value.ranges[`${key}_min`]?.trim() || value.ranges[`${key}_max`]?.trim());
  const units = new Map(metricsFor(value.kind).map((m) => [m.key, m.unit]));

  return (
    <form
      className="flex flex-col gap-3"
      onSubmit={(e) => e.preventDefault()}
      aria-label="絞り込み"
    >
      <div className="flex items-center justify-between pb-1">
        <h2 className="text-sm">絞り込み</h2>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() =>
            onChange({
              ...DEFAULT_FILTERS,
              kind: value.kind,
              query: value.query,
              sort: value.sort,
              order: value.order,
            })
          }
        >
          <RotateCcw aria-hidden />
          リセット
        </Button>
      </div>

      {stock && (
        <Section title="判定" count={FLAGS.filter((f) => value[f.key]).length} defaultOpen>
          <div className="flex flex-wrap gap-1.5">
            {FLAGS.map((f) => (
              <Chip
                key={f.key}
                on={value[f.key]}
                title={f.hint}
                onToggle={(on) => set({ [f.key]: on })}
              >
                {f.label}
              </Chip>
            ))}
          </div>
        </Section>
      )}

      {stock && (
        <Section
          title="市場・規模"
          count={value.markets.length + value.sizes.length}
          defaultOpen={value.markets.length + value.sizes.length > 0}
        >
          <ChipGroup legend="市場">
            {MARKETS.map((m) => (
              <Chip
                key={m}
                on={value.markets.includes(m)}
                onToggle={(on) => set({ markets: toggle(value.markets, m, on) })}
              >
                {m}
              </Chip>
            ))}
          </ChipGroup>
          <ChipGroup
            legend={
              <>
                規模
                <span className="font-normal text-muted-foreground">（TOPIX の区分）</span>
                <InfoTip label="規模" text={SIZE_TIP} />
              </>
            }
          >
            {SIZES.map((s) => (
              <Chip
                key={s.key}
                on={value.sizes.includes(s.key)}
                title={s.hint}
                onToggle={(on) => set({ sizes: toggle(value.sizes, s.key, on) })}
              >
                {s.label}
              </Chip>
            ))}
          </ChipGroup>
        </Section>
      )}

      {stock && (
        <Section title="業種" count={value.sectors.length} defaultOpen={value.sectors.length > 0}>
          <div className="grid grid-cols-2 gap-x-2 gap-y-2">
            {SECTORS33.map((s) => (
              <Label key={s} className="font-normal text-xs">
                <Checkbox
                  checked={value.sectors.includes(s)}
                  onCheckedChange={(c) => set({ sectors: toggle(value.sectors, s, c === true) })}
                />
                {s}
              </Label>
            ))}
          </div>
        </Section>
      )}

      {metricGroupsFor(value.kind).map((g) => {
        // 利回りの過去5年比（高い・ふつう・低い）は「割安さ」に入れる
        const withValuation = g.key === "value";
        const count = g.keys.filter(filled).length + (withValuation && value.valuation ? 1 : 0);
        return (
          <Section
            key={g.key}
            title={g.label}
            count={count}
            defaultOpen={g.open === true || count > 0}
          >
            {withValuation && (
              <div className="flex flex-col gap-1.5">
                <span className="flex items-center gap-1 text-xs text-muted-foreground">
                  <Label htmlFor={valuationId} className="font-normal">
                    {stock ? "配当" : "分配金"}利回りの過去5年比
                  </Label>
                  <InfoTip label="利回りの過去5年比" text={yieldPercentileTip(value.kind)} />
                </span>
                <Select
                  value={value.valuation || ALL}
                  onValueChange={(v) => set({ valuation: (v === ALL ? "" : v) as Valuation })}
                >
                  <SelectTrigger id={valuationId} className="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value={ALL}>すべて</SelectItem>
                    <SelectItem value="cheap">高い（上位20%。株価は過去と比べて安い）</SelectItem>
                    <SelectItem value="neutral">ふつう</SelectItem>
                    <SelectItem value="expensive">
                      低い（下位20%。株価は過去と比べて高い）
                    </SelectItem>
                  </SelectContent>
                </Select>
              </div>
            )}
            {g.keys.map((key) => {
              const minKey = `${key}_min` as const;
              const maxKey = `${key}_max` as const;
              const label = metricLabel(key, value.kind);
              const unit = units.get(key);
              // 名前と下限・上限を1行に並べ、縦の長さを半分にする
              return (
                <RangeField
                  key={key}
                  label={label}
                  unit={unit ? UNIT_SUFFIX[unit] : undefined}
                  tip={metricTip(key, value.kind)}
                  value={{ min: value.ranges[minKey], max: value.ranges[maxKey] }}
                  onChange={(b, v) => setRange(b === "min" ? minKey : maxKey, v)}
                />
              );
            })}
          </Section>
        );
      })}
    </form>
  );
}
