import { describe, expect, it } from "vitest";
import { lowestPriceText, rangesText, worksText } from "./format";
import { dataSchema, toData, toDataChange } from "./schemas/development";
import { inventado } from "./test-support";

describe("texts of a development", () => {
  it("joins what is known, and says equal ends once", () => {
    expect(rangesText(inventado)).toBe("65 a 116 m² · 2 a 4 quartos");
    expect(
      rangesText({ area_range: { from: "65", to: "65.00", unit: "square_meter" }, bedrooms_range: { from: 2, to: 2 } }),
    ).toBe("65 m² · 2 quartos");
    expect(rangesText({ area_range: null, bedrooms_range: null })).toBe("");
    expect(worksText(inventado)).toBe("Em obras · Entrega em 12/2028");
    expect(worksText({ works: null, delivery_month: null })).toBe("");
  });

  it("tells no price from no floor plan available", () => {
    expect(lowestPriceText(inventado)).toBe("a partir de R$ 596.000,00");
    expect(lowestPriceText({ lowest_price_cents: null, has_only_unavailable_plans: false })).toBe("Preço não informado");
    expect(lowestPriceText({ lowest_price_cents: null, has_only_unavailable_plans: true })).toBe(
      "Nenhuma planta disponível",
    );
  });
});

describe("delivery", () => {
  const typed = (delivery: string) => ({ ...toData(inventado), delivery });

  it("reads the month and the year", () => {
    expect(toData(inventado).delivery).toBe("12/2028");
    expect(toDataChange(typed(" 3/2029 ")).delivery_month).toBe("2029-03");
    expect(toDataChange(typed("")).delivery_month).toBeNull();
  });

  it.each(["13/2028", "00/2028", "2028-12", "12/28"])("refuses %s", (delivery) => {
    expect(dataSchema.safeParse(typed(delivery)).success).toBe(false);
  });
});
