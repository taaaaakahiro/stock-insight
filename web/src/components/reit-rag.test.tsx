import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { ReitAssessmentContent, ReitSectorsContent } from "./reit-rag";

describe("saved REIT analysis", () => {
  it("shows a failed refresh without representing the old result as today's evaluation", () => {
    const html = renderToStaticMarkup(
      <ReitAssessmentContent
        error={false}
        data={{ status: "ready", update_status: "failed", price_date: "2026-10-23", items: [] }}
      />,
    );
    expect(html).toContain("更新未完了・前回の結果");
    expect(html).toContain("2026-10-23");
  });
  it("shows unavailable returns as missing instead of zero or an upward trend", () => {
    const html = renderToStaticMarkup(
      <ReitSectorsContent
        onSelect={() => {}}
        error={false}
        data={{
          status: "ready",
          items: [
            {
              sector: "hotel",
              members: ["a", "b"],
              periods: [
                {
                  sessions: 21,
                  return: null,
                  direction: "unavailable",
                  available: 1,
                  count: 2,
                  up_share: null,
                  series: [],
                },
              ],
            },
          ],
        }}
      />,
    );
    expect(html).toContain("判定保留");
    expect(html).not.toContain("0.0%");
    expect(html).toContain("分配金を含みません");
  });
  it("shows axis-specific positive labels and quantitative grounds", () => {
    const axis = (status: "positive" | "neutral" | "caution" | "unavailable") => ({
      status,
      reason: "定量指標に基づく説明",
      evidence_ids: ["qmetric:test"],
      score: 72.5,
      coverage: 0.8,
    });
    const fixed = {
      status: "positive" as const,
      score: 72.5,
      coverage: 0.8,
      metrics: [
        {
          id: "qmetric:test",
          metric_key: "test",
          label: "テスト指標",
          unit: "ratio",
          value: 0.12,
          percentile: 72.5,
          status: "scored",
          axis_weight: 1,
        },
        {
          id: "qmetric:audit",
          metric_key: "audit",
          label: "監査対象指標",
          unit: "ratio",
          value: null,
          percentile: null,
          status: "audit_hold",
          axis_weight: 1,
        },
      ],
      missing: [{ metric_key: "missing", label: "不足テスト指標", status: "missing" }],
      red_flags: [
        { metric_key: "test", metric_id: "qmetric:test", message: "テスト確認条件", value: 0.12 },
      ],
    };
    const html = renderToStaticMarkup(
      <ReitAssessmentContent
        error={false}
        data={{
          status: "ready",
          items: [
            {
              code: "8951",
              model: "test",
              version: "v4",
              assessment: {
                axes: { income: axis("positive"), debt: axis("positive"), value: axis("positive") },
                facts: [],
                missing_information: [],
              },
              evidence: [],
              axis_assessments: { income: fixed, debt: fixed, value: fixed },
              quantitative: {
                status: "ready",
                as_of_date: "2026-10-23",
                audit_hold: true,
              },
            },
          ],
        }}
      />,
    );
    expect(html).toContain("安定性の目安あり");
    expect(html).toContain("借入余裕の目安あり");
    expect(html).toContain("割安の目安あり");
    expect(html).toContain("定量評価基準日");
    expect(html).toContain("2026-10-23");
    expect(html).toContain("軸スコア");
    expect(html).toContain("入力充足率");
    expect(html).toContain("テスト指標");
    expect(html).toContain("テスト確認条件");
    expect(html).toContain("不足テスト指標");
    expect(html).toContain("原資料再確認中");
    expect(html).toContain("出典再確認中のため総合点と全体充足率は保留");
  });
  it("renders model text as text and includes the retrieved source", () => {
    const unavailable = { status: "unavailable" as const, reason: "資料不足", evidence_ids: [] };
    const html = renderToStaticMarkup(
      <ReitAssessmentContent
        error={false}
        data={{
          status: "ready",
          items: [
            {
              code: "8951",
              model: "test",
              version: "v2",
              assessment: {
                axes: { income: unavailable, debt: unavailable, value: unavailable },
                facts: [{ topic: "debt", chunk_id: "one", quote: "<script>bad()</script>" }],
                missing_information: ["NAV"],
              },
              evidence: [
                {
                  id: "one",
                  body: "<script>bad()</script>",
                  location: "block:1",
                  source_url:
                    "https://disclosure2dl.edinet-fsa.go.jp/searchdocument/pdf/example.pdf",
                  period_end: "2026-06-30",
                  submitted: "2026-08-01",
                },
              ],
            },
          ],
        }}
      />,
    );
    expect(html).not.toContain("<script>");
    expect(html).toContain("&lt;script&gt;");
    expect(html).toContain("EDINET原資料");
  });
});
