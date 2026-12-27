import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { CompanyProfile } from "@/lib/api";
import { CompanyProfileCard } from "./company-profile";

const base: CompanyProfile = {
  source: { doc_id: "S100TEST", submitted: "2026-06-20", period_end: "2026-03-31" },
  business_text: "当社グループは計測機器の製造・販売を行っています。",
  shareholder_benefit: {
    status: "present",
    text: "100株以上の株主に1,000円分の優待品を贈呈",
  },
  segments: {
    scope: "consolidated",
    revenue_basis: "external_customers",
    rows: [
      {
        name: "計測機器",
        type: "segment",
        revenue: 80_000_000_000,
        revenue_ratio: 0.8,
        profit: 8_000_000_000,
        profit_basis: "operating_income",
      },
      {
        name: "その他",
        type: "other",
        revenue: 20_000_000_000,
        revenue_ratio: 0.2,
        profit: null,
        profit_basis: null,
      },
    ],
    unavailable_reason: null,
  },
};

describe("company profile", () => {
  it("shows business, segment ratios, benefit and source dates", () => {
    const html = renderToStaticMarkup(<CompanyProfileCard profile={base} />);
    expect(html).toContain("会社概要");
    expect(html).toContain("2026/06/20 提出");
    expect(html).toContain("2026/03/31期");
    expect(html).toContain("計測機器の製造");
    expect(html).toContain("80.0%");
    expect(html).toContain("800億円");
    expect(html).toContain("1,000円分の優待品");
    expect(html).toContain("最新の有価証券報告書時点");
  });

  it("shows an explicit absence of shareholder benefit as none", () => {
    const html = renderToStaticMarkup(
      <CompanyProfileCard
        profile={{
          ...base,
          shareholder_benefit: { status: "none", text: "該当事項はありません。" },
        }}
      />,
    );
    expect(html).toContain("なし");
    expect(html).not.toContain("特典欄から判定できません");
    expect(html).not.toContain("まだ取り込んでいません。。</p>");
  });

  it("uses a reasoned empty state for a single segment without hiding other sections", () => {
    const html = renderToStaticMarkup(
      <CompanyProfileCard
        profile={{
          ...base,
          segments: {
            scope: null,
            revenue_basis: "external_customers",
            rows: [],
            unavailable_reason: "single_segment",
          },
        }}
      />,
    );
    expect(html).toContain("単一セグメント");
    expect(html).toContain("計測機器の製造");
    expect(html).toContain("1,000円分の優待品");
    expect(html).not.toContain("<th>セグメント</th>");
  });

  it("distinguishes not-yet-refetched values from an explicit absence", () => {
    const html = renderToStaticMarkup(
      <CompanyProfileCard profile={{ ...base, shareholder_benefit: null, segments: null }} />,
    );
    expect(html).toContain("株主優待をまだ取り込んでいません");
    expect(html).toContain("売上構成をまだ取り込んでいません");
    expect(html).not.toContain(">なし</p>");
  });
});
