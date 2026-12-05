import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { rankingsParams } from "./reit-ranking-page";
import { ReitGateway } from "./screening-page";

describe("rankingsParams", () => {
  it("converts percent inputs to ratios and keeps blanks out", () => {
    const params = rankingsParams({
      sector: "hotel",
      min_yield: "4.5",
      max_floating_ratio: "",
      max_ltv: "60",
      min_coverage: "80",
      as_of: "2026-01-31",
    });
    expect(params.get("sector")).toBe("hotel");
    expect(params.get("as_of")).toBe("2026-01-31");
    expect(params.get("min_yield")).toBe("0.045");
    expect(params.get("max_ltv")).toBe("0.6");
    // 充足率はすでに割合ではなく % のまま入力する（換算なし）
    expect(params.get("min_coverage")).toBe("80");
    expect(params.has("max_floating_ratio")).toBe(false);
  });

  it("ignores inputs that are not numbers", () => {
    const params = rankingsParams({
      sector: "",
      min_yield: "abc",
      max_floating_ratio: "1,200",
      max_ltv: "　",
      min_coverage: "",
      as_of: "",
    });
    expect(params.toString()).toBe("max_floating_ratio=12");
  });
});

describe("ReitGateway", () => {
  it("shows a link to the J-REIT tab instead of a list", () => {
    const html = renderToStaticMarkup(<ReitGateway />);
    expect(html).toContain("J-REITランキング");
    expect(html).not.toContain("一覧");
  });
});
