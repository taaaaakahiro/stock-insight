import { describe, expect, it } from "vitest";
import { confirmedFixedRatio } from "@/components/reit-debt";
import type { ReitDetail } from "@/lib/api";

const mix = (overrides: Partial<ReitDetail["rate_mix"]> = {}): ReitDetail["rate_mix"] => ({
  fixed: 30,
  swap_fixed: 20,
  swap_amount_only: 10,
  floating: 20,
  unknown: 10,
  bonds: 10,
  ...overrides,
});

describe("confirmedFixedRatio", () => {
  it("counts only fixed-rate amounts confirmed in the filing", () => {
    // 投資法人債10と記載なし10は分子に入れない: (30+20+10)/100
    expect(confirmedFixedRatio(mix())).toBeCloseTo(0.6);
  });

  it("returns null when interest-bearing debt is zero", () => {
    expect(
      confirmedFixedRatio(
        mix({ fixed: 0, swap_fixed: 0, swap_amount_only: 0, floating: 0, unknown: 0, bonds: 0 }),
      ),
    ).toBeNull();
  });
});
