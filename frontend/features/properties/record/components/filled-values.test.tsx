import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { flat } from "../../shared/test-support";
import { FeatureValues } from "./features-section";
import { PriceValuesOf } from "./prices-section";

const terms = () => screen.queryAllByRole("term").map(({ textContent }) => textContent);

describe("the values of a property", () => {
  it("shows what is filled, with zero and no as answers, and names the rest in one line", () => {
    render(<FeatureValues property={{ ...flat, floor: 0, furnished: false, suites: null, built_in: null }} />);
    expect(terms()).toEqual(expect.arrayContaining(["Andar", "Mobiliado", "Quartos"]));
    expect(terms()).not.toContain("Suítes");
    expect(screen.getByText(/^Não informado: /)).toHaveTextContent("Não informado: suítes, ano de construção.");
  });

  it("keeps the abbreviation of a tax, and says only once that there is nothing", () => {
    const empty = { sale_price_cents: null, condominium_fee_cents: null, accepts_financing: null, property_tax_cents: null };
    const { rerender } = render(<PriceValuesOf property={{ ...flat, ...empty, accepts_exchange: false }} />);
    expect(terms()).toEqual(["Aceita permuta"]);
    expect(screen.getByText("Não informado: preço de venda, condomínio por mês, IPTU, aceita financiamento.")).toBeInTheDocument();
    rerender(<PriceValuesOf property={{ ...flat, ...empty }} />);
    expect(terms()).toEqual([]);
    expect(screen.getByText("Nada informado.")).toBeInTheDocument();
  });
});
