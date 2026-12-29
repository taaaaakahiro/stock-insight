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

type BusinessDisplayLine =
  | { kind: "heading"; text: string }
  | { kind: "segment"; label: string; text: string }
  | { kind: "paragraph"; text: string };

/** 企業説明を画面表示用の行に分ける。語句は変えず、空白と区切りだけを使う */
export function businessDisplayLines(text: string): BusinessDisplayLine[] {
  const normalized = text.replace(/\r\n?/g, "\n").trim();
  if (!normalized) return [];
  const lines = normalized.includes("\n")
    ? normalized.split("\n")
    : splitFlatTextAtSentences(normalized);
  return lines.flatMap((line) => structuredLine(cleanSpaces(line)));
}

function cleanSpaces(text: string) {
  return text.trim().replace(/[\t \u3000]+/g, " ");
}

/** 改行を失った旧データ向けの fallback。句点のあとを行の区切りにする */
function splitFlatTextAtSentences(text: string) {
  const source = cleanSpaces(text);
  const lines: string[] = [];
  let start = 0;
  for (let i = 0; i < source.length; i++) {
    if (source[i] !== "。") continue;
    let end = i + 1;
    while (end < source.length && "」』）)]】".includes(source.charAt(end))) {
      end++;
    }
    const line = source.slice(start, end).trim();
    if (line) lines.push(line);
    start = end;
    i = end - 1;
  }
  const tail = source.slice(start).trim();
  if (tail) lines.push(tail);
  return lines;
}

const SEGMENT_LEADER_BODY = "…{4,}|‥{4,}|\\.{6,}";
const SEGMENT_AT_START = new RegExp(
  `^([^。…‥.\\s][^。]{0,39}?)(?:${SEGMENT_LEADER_BODY})\\s*(.*)$`,
);
const EMBEDDED_SEGMENT = new RegExp(
  `[。]([」』）)\\]】]*)\\s*([^。…‥.\\s][^。]{0,39}?)((?:${SEGMENT_LEADER_BODY}))`,
);

function embeddedSegmentStart(text: string) {
  const match = text.match(EMBEDDED_SEGMENT);
  if (!match || match.index === undefined) return -1;
  const [, , label = "", leader = ""] = match;
  return match.index + match[0].length - label.length - leader.length;
}

function structuredLine(line: string): BusinessDisplayLine[] {
  if (!line) return [];
  const heading = line.match(/^((?:\d+\s*)?【[^】]+】)\s*(.*)$/);
  if (heading) {
    const [, headingText = "", rest = ""] = heading;
    if (!rest) return [{ kind: "heading", text: headingText }];
    return [{ kind: "heading", text: headingText }, ...structuredLine(rest)];
  }
  const segment = line.match(SEGMENT_AT_START);
  if (segment) {
    const [, label = "", body = ""] = segment;
    const embeddedAt = embeddedSegmentStart(body);
    if (embeddedAt >= 0) {
      return [
        {
          kind: "segment",
          label: label.trim(),
          text: body.slice(0, embeddedAt).trim(),
        },
        ...structuredLine(body.slice(embeddedAt)),
      ];
    }
    return [{ kind: "segment", label: label.trim(), text: body.trim() }];
  }
  const embeddedAt = embeddedSegmentStart(line);
  if (embeddedAt > 0) {
    const before = line.slice(0, embeddedAt).trim();
    const lines: BusinessDisplayLine[] = before ? [{ kind: "paragraph", text: before }] : [];
    return [...lines, ...structuredLine(line.slice(embeddedAt))];
  }
  return [{ kind: "paragraph", text: line }];
}

function ExpandableText({ text, initialChars }: { text: string; initialChars: number }) {
  const [open, setOpen] = useState(false);
  const long = text.length > initialChars;
  const shown = open || !long ? text : `${text.slice(0, initialChars)}…`;
  const lines = businessDisplayLines(shown);
  const keyCounts = new Map<string, number>();
  const keyedLines = lines.map((line) => {
    const base =
      line.kind === "segment"
        ? `${line.kind}:${line.label}:${line.text}`
        : `${line.kind}:${line.text}`;
    const occurrence = keyCounts.get(base) ?? 0;
    keyCounts.set(base, occurrence + 1);
    return { line, key: `${base}#${occurrence}` };
  });
  return (
    <div>
      <div className="space-y-2 text-sm leading-relaxed">
        {keyedLines.map(({ line, key }) => {
          if (line.kind === "heading") {
            return (
              <p key={key} className="font-medium">
                {line.text}
              </p>
            );
          }
          if (line.kind === "segment") {
            return (
              <div key={key} className="space-y-1">
                <p className="font-medium">{line.label}</p>
                {line.text && <p>{line.text}</p>}
              </div>
            );
          }
          return <p key={key}>{line.text}</p>;
        })}
      </div>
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

const BENEFIT_BREAK_BEFORE = new RegExp(
  [
    "\\(\\d{1,2}\\)",
    "[①-⑳]",
    "[・●◆■□▲△○◎◇◯]",
    "※",
    "\\d{1,2}[.)](?=[^\\d\\s])",
    "\\d[\\d,]*単元\\(\\d[\\d,]*株\\)以上",
    "中間株主優待",
    "期末株主優待",
    "\\(参考情報\\)",
    "株主に対する特典",
    "\\d[\\d,]*株(?:以上|[~〜～-])",
    "\\d+(?=株主優待制度の内容|対象者|贈呈基準)",
    "\\d+\\s+(?=\\S{0,30}(?:優待|割引|ポイント))",
    "持株数(?=優待内容)",
    "保有株式数(?=優待内容|①進呈)",
    "優待の内容(?=保有株式数)",
    "発行枚数",
    "進呈条件",
    "進呈ポイント数",
  ].join("|"),
  "g",
);

/** 改行を失った株主優待本文を、語句を変えずに行へ分ける。改行済みの本文はそのまま使う */
export function benefitDisplayText(text: string): string {
  const normalized = text.replace(/\r\n?/g, "\n").trim();
  if (!normalized || normalized.includes("\n")) return normalized;
  const points: number[] = [];
  for (const match of normalized.matchAll(BENEFIT_BREAK_BEFORE)) {
    const index = match.index;
    const token = match[0];
    if (index === 0) continue;
    // 数字の途中から始まる一致（10,000株の途中など）は区切りにしない
    if (/^\d/.test(token) && /[\d,]/.test(normalized.charAt(index - 1))) continue;
    // 箇条書き・注記の先頭にある株数は、その行の本文として残す
    if (/^\d/.test(token) && /[・●◆■□▲△○◎◇◯※]\s*$/.test(normalized.slice(0, index))) {
      continue;
    }
    points.push(index);
  }
  const lines: string[] = [];
  let start = 0;
  for (const point of [...new Set(points)].sort((a, b) => a - b)) {
    lines.push(normalized.slice(start, point));
    start = point;
  }
  lines.push(normalized.slice(start));
  return lines
    .flatMap((line) => splitAtSentences(line))
    .map((line) => line.trim())
    .filter(Boolean)
    .join("\n");
}

function splitAtSentences(line: string): string[] {
  const out: string[] = [];
  let start = 0;
  for (const match of line.matchAll(/。[」』）)\]】]*/g)) {
    const end = match.index + match[0].length;
    if (end < line.length) {
      out.push(line.slice(start, end));
      start = end;
    }
  }
  out.push(line.slice(start));
  return out;
}

function BenefitText({ text }: { text: string }) {
  const display = benefitDisplayText(text);
  const long = display.length > BENEFIT_INITIAL_CHARS;
  const shown = long ? `${display.slice(0, BENEFIT_INITIAL_CHARS)}…` : display;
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
