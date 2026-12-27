import { expect, it } from "vitest";
import { leastOf } from "./arrange";
import { entryOf, periodsOf } from "./catalog";
import { freeName, longestName } from "./panels";
import { arrangementsOf } from "./ready-panel";

it("numbers a name that is taken, and never passes the length of the server", () => {
  expect(freeName("Vendas", [])).toBe("Vendas");
  expect(freeName("Vendas", ["Vendas", "Vendas 2"])).toBe("Vendas 3");
  const long = "é".repeat(80);
  const first = freeName(long, []);
  expect([...first]).toHaveLength(longestName);
  expect([...freeName(long, [first])]).toHaveLength(longestName);
});

const everything = { bookId: "livro", seesDeals: true, seesProperties: true, seesRentals: true, creditCards: [{ id: "azul", name: "Azul", due_on: "2027-01-12" }] };

it("makes the arrangements only of cards that the catalog has, whole and with a code of their own", () => {
  const all = arrangementsOf(everything);
  expect(all.map(({ name }) => name)).toEqual(["Visão geral", "Dinheiro do mês", "Vendas e clientes", "Imóveis"]);
  for (const { cards } of all) {
    expect(new Set(cards.map(({ id }) => id)).size).toBe(cards.length);
    for (const card of cards) {
      const least = leastOf(card);
      expect(card.width).toBeGreaterThanOrEqual(least.width);
      expect(card.height).toBeGreaterThanOrEqual(least.height);
      if (card.kind === "formula") continue;
      expect(entryOf(card)).toBeDefined();
      if (card.period) expect(periodsOf(card)).toContain(card.period);
    }
  }
});

it("offers nothing of an area that the person does not open", () => {
  const namesOf = (change: Partial<typeof everything>) => arrangementsOf({ ...everything, ...change }).map(({ name }) => name);
  expect(namesOf({ bookId: undefined })).toEqual(["Visão geral", "Vendas e clientes", "Imóveis"]);
  expect(namesOf({ seesDeals: false, seesProperties: false })).toEqual(["Visão geral", "Dinheiro do mês"]);
  const [, , , properties] = arrangementsOf({ ...everything, seesRentals: false });
  expect(properties.cards.map(({ title }) => title)).toEqual(["Imóveis por situação", "Negócios abertos por etapa"]);
});
