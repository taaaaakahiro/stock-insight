import { Check, ChevronDown } from "lucide-react";
import { useState } from "react";
import { InfoTip } from "@/components/info-tip";
import { Input } from "@/components/ui/input";
import { isInvalidInput } from "@/lib/filters";
import { cn } from "@/lib/utils";

/** 押して入れ・切りする条件（チェックボックスの縦並びより場所を取らず、スマホでも押しやすい） */
export function Chip({
  on,
  onToggle,
  title,
  children,
}: {
  on: boolean;
  onToggle: (on: boolean) => void;
  title?: string;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-pressed={on}
      title={title}
      onClick={() => onToggle(!on)}
      className={cn(
        "inline-flex min-h-8 items-center gap-1 rounded-full border px-3 py-1 text-xs transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring/50",
        on
          ? "border-primary bg-primary/15 text-foreground"
          : "text-muted-foreground hover:text-foreground",
      )}
    >
      {on && <Check aria-hidden className="size-3" />}
      {children}
    </button>
  );
}

export function ChipGroup({
  legend,
  children,
}: {
  legend: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="mb-2 flex items-center gap-1 text-sm font-medium">{legend}</legend>
      <div className="flex flex-wrap gap-1.5">{children}</div>
    </fieldset>
  );
}

/**
 * 畳めるまとまり。最初に開くかは表示したときだけ決め、あとは利用者に任せる
 * （open を条件から毎回決めると、入力を消した瞬間に閉じてしまう）
 */
export function Section({
  title,
  count,
  defaultOpen,
  children,
}: {
  title: string;
  count: number;
  defaultOpen: boolean;
  children: React.ReactNode;
}) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <details
      className="group border-t pt-3"
      open={open}
      onToggle={(e) => setOpen(e.currentTarget.open)}
    >
      <summary className="flex cursor-pointer list-none items-center justify-between text-sm font-medium">
        <span>
          {title}
          {count > 0 && (
            <span className="ml-1.5 rounded-full bg-primary/15 px-1.5 text-xs tabular-nums">
              {count}
            </span>
          )}
        </span>
        <ChevronDown aria-hidden className="size-4 transition-transform group-open:rotate-180" />
      </summary>
      <div className="mt-3 flex flex-col gap-3">{children}</div>
    </details>
  );
}

/** 下限・上限の数値欄。bound で片側だけの欄にも使う */
export function RangeField({
  label,
  unit,
  tip,
  bound = "both",
  value,
  onChange,
}: {
  label: string;
  unit?: string;
  tip?: string;
  bound?: "both" | "min" | "max";
  value: { min?: string; max?: string };
  onChange: (bound: "min" | "max", v: string) => void;
}) {
  const input = (b: "min" | "max", placeholder: string) => (
    <Input
      inputMode="decimal"
      placeholder={placeholder}
      aria-label={`${label}の${placeholder}`}
      aria-invalid={isInvalidInput(value[b]) || undefined}
      value={value[b] ?? ""}
      onChange={(e) => onChange(b, e.target.value)}
      className="h-8 px-2 text-right tabular-nums"
    />
  );
  return (
    <div
      className={cn(
        "grid items-center gap-x-1.5",
        bound === "both" ? "grid-cols-[1fr_4.25rem_auto_4.25rem]" : "grid-cols-[1fr_4.25rem]",
      )}
    >
      <span className="flex min-w-0 items-center gap-1 text-xs leading-tight text-muted-foreground">
        <span>
          {label}
          {unit && <span className="whitespace-nowrap">（{unit}）</span>}
        </span>
        {tip && <InfoTip label={label} text={tip} />}
      </span>
      {bound !== "max" && input("min", "下限")}
      {bound === "both" && (
        <span className="text-xs text-muted-foreground" aria-hidden>
          〜
        </span>
      )}
      {bound !== "min" && input("max", "上限")}
    </div>
  );
}
