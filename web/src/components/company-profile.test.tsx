import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { CompanyProfile } from "@/lib/api";
import { benefitDisplayText, businessDisplayLines, CompanyProfileCard } from "./company-profile";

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

  it("splits a flat legacy business text at headings, sentences and segment leaders", () => {
    const lines = businessDisplayLines(
      "3【事業の内容】 当社グループは、電子部品の販売を行っております。当社グループの事業に係る位置付けは、次のとおりであります。電子部品事業………………当社が販売するほか、子会社においても販売しております。工業薬品事業………………当社が製造・販売しております。",
    );
    expect(lines[0]).toEqual({ kind: "heading", text: "3【事業の内容】" });
    expect(lines[1]).toEqual({
      kind: "paragraph",
      text: "当社グループは、電子部品の販売を行っております。",
    });
    expect(lines[2]).toEqual({
      kind: "paragraph",
      text: "当社グループの事業に係る位置付けは、次のとおりであります。",
    });
    expect(lines[3]).toEqual({
      kind: "segment",
      label: "電子部品事業",
      text: "当社が販売するほか、子会社においても販売しております。",
    });
    expect(lines[4]).toEqual({
      kind: "segment",
      label: "工業薬品事業",
      text: "当社が製造・販売しております。",
    });
  });

  it("keeps extracted line breaks and shows segment names as separate lines", () => {
    const html = renderToStaticMarkup(
      <CompanyProfileCard
        profile={{
          ...base,
          business_text:
            "3【事業の内容】\n当社グループは、電子部品の販売を行っております。\n電子部品事業………………当社が販売しております。",
        }}
      />,
    );
    expect(html).toContain("3【事業の内容】");
    expect(html).toContain("電子部品事業</p><p>当社が販売しております。");
  });

  it("splits multiple dotted segment names in the same extracted paragraph", () => {
    const lines = businessDisplayLines(
      "3【事業の内容】\n電子部品事業………………電子部品を販売します。工業薬品事業………………工業薬品を製造します。\n当社グループは2つの事業を営んでおります。なお、事業区分は報告セグメントと同一であります。",
    );
    expect(lines).toEqual([
      { kind: "heading", text: "3【事業の内容】" },
      {
        kind: "segment",
        label: "電子部品事業",
        text: "電子部品を販売します。",
      },
      {
        kind: "segment",
        label: "工業薬品事業",
        text: "工業薬品を製造します。",
      },
      {
        kind: "paragraph",
        text: "当社グループは2つの事業を営んでおります。なお、事業区分は報告セグメントと同一であります。",
      },
    ]);
  });

  it("formats a flattened shareholder benefit at sentence, share-count, list and note boundaries", () => {
    const formatted = benefitDisplayText(
      "1株主優待制度の内容株主ご優待券を贈呈 2対象者100株以上の株主 3贈呈基準年1回3月31日現在の株主に贈呈します。 持株数優待内容100株以上 500株未満①株主ご優待券20枚 (2,000円相当)500株以上 1,000株未満①株主ご優待券40枚 (4,000円相当) ※それぞれのいずれかを選択となります。",
    );
    expect(formatted).toMatch(/^1株主優待制度の内容/);
    expect(formatted).toContain("\n2対象者");
    expect(formatted).toContain("\n3贈呈基準");
    expect(formatted).toContain("\n持株数");
    expect(formatted).toContain("\n100株以上 500株未満");
    expect(formatted).toContain("\n①株主ご優待券20枚");
    expect(formatted).toContain("\n500株以上 1,000株未満");
    expect(formatted).toContain("\n※それぞれのいずれかを選択となります。");
    expect(formatted).not.toContain("100株以上\n500株未満");
  });

  it("formats bullets and section markers found in flattened benefit text", () => {
    const formatted = benefitDisplayText(
      "毎年7月31日現在の株主様に贈呈いたします。 ■7月31日現在の株主様で所有株式数が100株以上の株主様・リフト1日券割引チケット 7枚・温泉施設の割引チケット 2枚 ※10,000株以上はさらに特典があります。中間株主優待1月31日現在の株主様が対象です。(参考情報)2026年1月発行分",
    );
    expect(formatted).toContain("\n■7月31日現在");
    expect(formatted).toContain("\n・リフト1日券割引チケット 7枚");
    expect(formatted).toContain("\n・温泉施設の割引チケット 2枚");
    expect(formatted).toContain("\n※10,000株以上はさらに特典があります。");
    expect(formatted).toContain("\n中間株主優待");
    expect(formatted).toContain("\n(参考情報)2026年1月発行分");
  });

  it("keeps line structure extracted from ixbrl as-is", () => {
    const text = "100株以上 1,000円分を贈呈\n200株以上 2,000円分を贈呈";
    expect(benefitDisplayText(text)).toBe(text);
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
