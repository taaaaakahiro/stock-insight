import { describe, expect, it } from "vitest";
import { confirmedFixedRatio } from "@/components/reit-debt";
import type { ReitDetail } from "@/lib/api";

const detail = (
  mix: Partial<ReitDetail["rate_mix"]> = {},
  balance: Partial<ReitDetail["balance"]> = {},
  loans = "一致",
): Pick<ReitDetail, "balance" | "rate_mix" | "checks"> => ({
  balance: { short_loans: 40, long_loans: 50, bonds: 10, ...balance },
  rate_mix: {
    fixed: 30,
    swap_fixed: 20,
    swap_amount_only: 10,
    floating: 20,
    unknown: 10,
    bonds: 10,
    ...mix,
  },
  checks: { loans, properties: "一致" },
});

describe("confirmedFixedRatio", () => {
  it("counts only fixed-rate amounts confirmed in the filing", () => {
    // 投資法人債10と記載なし10は分子に入れない: (30+20+10)/100
    expect(confirmedFixedRatio(detail())).toBeCloseTo(0.6);
  });

  it("uses the balance-sheet interest-bearing debt as the denominator", () => {
    // 確認できた固定60だけでなく、貸借対照表の120を分母にする: (30+20+10)/120
    expect(confirmedFixedRatio(detail({}, { long_loans: 70 }))).toBeCloseTo(0.5);
  });

  it("returns null when loan detail reconciliation failed", () => {
    expect(confirmedFixedRatio(detail({}, {}, "ずれ"))).toBeNull();
    expect(confirmedFixedRatio(detail({}, {}, "明細なし"))).toBeNull();
  });

  it("returns null when interest-bearing debt is zero", () => {
    expect(
      confirmedFixedRatio(
        detail(
          { fixed: 0, swap_fixed: 0, swap_amount_only: 0, floating: 0, unknown: 0, bonds: 0 },
          { short_loans: 0, long_loans: 0, bonds: 0 },
        ),
      ),
    ).toBeNull();
  });
});
