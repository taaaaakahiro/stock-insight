import { useState } from "react";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import type { CompanyProfile } from "@/lib/api";
import { oku, pct, ymd } from "@/lib/format";
import { cn } from "@/lib/utils";

const BUSINESS_INITIAL_CHARS = 480;
const BENEFIT_INITIAL_CHARS = 1200;

const SEGMENT_UNAVAILABLE: Record<string, string> = {
  not_tagged: "有価証券報告書のXBRLにセグメント別の外部顧客売上高が記入されていません。",
  single_segment: "単一セグメントの会社なので、売上構成表はありません。",
  missing_labels: "会社独自のセグメント名をXBRLの日本語ラベルから解決できませんでした。",
  unsupported_standard: "米国基準の会社は売上構成の対象外です。",
  fetch_failed: "売上構成のXBRLを取得できていない可能性があります。",
  unreadable: "売上構成のXBRLを読み取れませんでした。",
};

const PROFIT_BASIS: Record<string, string> = {
  operating_income: "営業利益",
  segment_profit: "セグメント利益",
  ordinary_income: "経常利益",
  profit_before_tax: "税引前利益",
};

/** 銘柄詳細の会社概要。有報の原文抜粋と構造化した値だけを出し、HTMLやAI生成文は埋め込まない */
export function CompanyProfileCard({ profile }: { profile: CompanyProfile | null }) {
  if (!profile) {
    return (
      <div className="rounded-xl border p-4">
        <h3 className="mb-2 text-sm">会社概要</h3>
        <p className="text-sm text-muted-foreground">
          有価証券報告書（EDINET）をまだ取り込んでいません。
        </p>
      </div>
    );
  }
  const pdf = `https://disclosure2dl.edinet-fsa.go.jp/searchdocument/pdf/${profile.source.doc_id}.pdf`;
  return (
    <div className="rounded-xl border p-4">
      <div className="mb-3 flex flex-wrap items-baseline justify-between gap-2">
        <h3 className="text-sm">会社概要</h3>
        <span className="text-xs text-muted-foreground">
          有価証券報告書・{ymd(profile.source.submitted)} 提出
          {profile.source.period_end ? `・${ymd(profile.source.period_end)}期` : ""}
        </span>
      </div>
      <div className="flex flex-col gap-5">
        <section aria-labelledby="company-business">
          <h4 id="company-business" className="mb-2 text-sm font-medium">
            企業説明
          </h4>
          {profile.business_text ? (
            <ExpandableText text={profile.business_text} initialChars={BUSINESS_INITIAL_CHARS} />
          ) : (
            <p className="text-sm text-muted-foreground">
              有価証券報告書の事業内容をまだ取り込んでいません。
            </p>
          )}
        </section>
        <section aria-labelledby="company-segments">
          <h4 id="company-segments" className="mb-2 text-sm font-medium">
            売上構成
          </h4>
          <Segments profile={profile} />
        </section>
        <section aria-labelledby="shareholder-benefit">
          <h4 id="shareholder-benefit" className="mb-2 text-sm font-medium">
            株主優待
          </h4>
          <ShareholderBenefit benefit={profile.shareholder_benefit} />
        </section>
      </div>
      <p className="mt-4 border-t pt-3 text-xs text-muted-foreground">
        最新の有価証券報告書時点の情報です。株主優待は提出後に新設・変更・廃止されることがあるため、
        投資判断前に適時開示・会社IRも確認してください。{` `}
        <a href={pdf} target="_blank" rel="noreferrer" className="underline">
          原文PDF
        </a>
        （書類管理番号 {profile.source.doc_id}）
      </p>
    </div>
  );
}

function ExpandableText({ text, initialChars }: { text: string; initialChars: number }) {
  const [open, setOpen] = useState(false);
  const long = text.length > initialChars;
  const shown = open || !long ? text : `${text.slice(0, initialChars)}…`;
  return (
    <div>
      <p className="whitespace-pre-line text-sm leading-relaxed">{shown}</p>
      {long && (
        <button
          type="button"
          className="mt-1 text-xs text-primary underline"
          onClick={() => setOpen((v) => !v)}
        >
          {open ? "閉じる" : "すべて表示"}
        </button>
      )}
    </div>
  );
}

function Segments({ profile }: { profile: CompanyProfile }) {
  const segments = profile.segments;
  if (!segments) {
    return <p className="text-sm text-muted-foreground">売上構成をまだ取り込んでいません。</p>;
  }
  if (segments.unavailable_reason) {
    return (
      <p className="text-sm text-muted-foreground">
        {SEGMENT_UNAVAILABLE[segments.unavailable_reason] ??
          "有価証券報告書から売上構成を判定できませんでした。"}
      </p>
    );
  }
  if (segments.rows.length === 0) {
    return (
      <p className="text-sm text-muted-foreground">
        有価証券報告書から売上構成を判定できませんでした。
      </p>
    );
  }
  const basis = [...new Set(segments.rows.map((r) => r.profit_basis).filter(Boolean))];
  return (
    <>
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>セグメント</TableHead>
            <TableHead className="text-right">外部顧客への売上高</TableHead>
            <TableHead className="text-right">構成比</TableHead>
            <TableHead className="text-right">セグメント利益</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {segments.rows.map((r) => (
            <TableRow key={`${r.type}-${r.name}`}>
              <TableCell>{r.name}</TableCell>
              <TableCell className="text-right tabular-nums">
                <Money v={r.revenue} />
              </TableCell>
              <TableCell className="text-right tabular-nums">{pct(r.revenue_ratio, 1)}</TableCell>
              <TableCell className="text-right tabular-nums">
                <Money v={r.profit} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
      <p className="mt-2 text-xs text-muted-foreground">
        構成比は表の外部顧客への売上高の合計を分母にしています。財務諸表計上額とは一致しないことがあります。
        {basis.length > 0 &&
          ` セグメント利益の段階: ${basis.map((b) => PROFIT_BASIS[b as string] ?? b).join("・")}`}
        {segments.scope === "non_consolidated" ? "（個別）" : ""}
      </p>
    </>
  );
}

function Money({ v }: { v: number | null }) {
  if (v == null) return <>—</>;
  return <span className={cn(v < 0 && "text-expensive")}>{v < 0 ? `▲${oku(-v)}` : oku(v)}</span>;
}

function ShareholderBenefit({ benefit }: { benefit: CompanyProfile["shareholder_benefit"] }) {
  if (!benefit) {
    return <p className="text-sm text-muted-foreground">株主優待をまだ取り込んでいません。</p>;
  }
  if (benefit.status === "none") {
    return <p className="text-sm">なし</p>;
  }
  if (benefit.status === "unknown") {
    return (
      <p className="text-sm text-muted-foreground">有価証券報告書の特典欄から判定できません。</p>
    );
  }
  return (
    <div>
      <p className="mb-1 text-sm font-medium">あり</p>
      {benefit.text ? (
        <BenefitText text={benefit.text} />
      ) : (
        <p className="text-sm text-muted-foreground">
          特典欄の本文を読み取れませんでした。原文PDFで確認してください。
        </p>
      )}
    </div>
  );
}

function BenefitText({ text }: { text: string }) {
  const long = text.length > BENEFIT_INITIAL_CHARS;
  const shown = long ? `${text.slice(0, BENEFIT_INITIAL_CHARS)}…` : text;
  return (
    <>
      <p className="whitespace-pre-line text-sm leading-relaxed">{shown}</p>
      {long && (
        <p className="mt-1 text-xs text-muted-foreground">
          長いため一部だけ表示しています。全文は原文PDFで確認してください。
        </p>
      )}
    </>
  );
}
