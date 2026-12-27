import { describe, expect, it } from "vitest";
import { addressSchema, unfinished } from "../schemas/site";
import { listing } from "./test-support";
import { endingSoon, reasonsOf, statusOf } from "./words";

type Purpose = ReturnType<typeof listing>["purposes"][number];
const sale: Purpose = { purpose: "sale", price_cents: 100, authorization_ends_on: "2026-12-31", holds: [] };
const rent: Purpose = { purpose: "rent", price_cents: 100, authorization_ends_on: "2026-12-20", holds: [] };
type Row = Parameters<typeof listing>[0];

it.each<[string, Row]>([
  ["No site", {}],
  ["Reservado, no site", { is_reserved: true }],
  ["No site só para venda", { purposes: [{ ...sale, holds: [] }, { ...rent, holds: ["authorization_over"] }] }],
  ["Fora: vendido", { is_shown: false, holds: ["not_checked", "sold"] }],
  ["Fora do mercado", { is_shown: false, holds: ["off_market"] }],
  ["Fora: sem autorização", { is_shown: false, holds: ["no_photo"], purposes: [{ ...sale, holds: ["no_authorization"] }] }],
  ["Fora: falta o arquivo assinado", { is_shown: false, purposes: [{ ...sale, holds: ["authorization_without_file"] }] }],
  ["Fora: sem preço", { is_shown: false, purposes: [{ ...sale, holds: ["no_price"] }] }],
  ["Fora: sem foto", { is_shown: false, holds: ["no_photo"] }],
  ["Falta conferir", { is_shown: false, holds: ["not_checked"] }],
])("says %s", (label, data) => {
  expect(statusOf(listing(data)).label).toBe(label);
});

describe("the reasons", () => {
  const texts = (data: Row) => reasonsOf(listing(data)).map(({ text }) => text);

  it("says of which purpose each one is, and once what is of the two", () => {
    expect(texts({ purposes: [{ ...sale, holds: [] }, { ...rent, holds: ["authorization_over"] }] })).toEqual([
      "Aluguel fora: a autorização venceu em 20/12/2026.",
    ]);
    const both = { holds: ["no_authorization" as const], authorization_ends_on: null };
    expect(texts({ purposes: [{ ...sale, ...both }, { ...rent, ...both }] })).toEqual(["Falta a autorização para anunciar."]);
    expect(texts({ purposes: [{ ...sale, holds: ["no_price"] }, { ...rent, holds: ["no_price"] }] })).toEqual([
      "Venda fora: falta o preço de venda.",
      "Aluguel fora: falta o valor do aluguel.",
    ]);
  });

  it("names the purpose that the authorization is for", () => {
    expect(texts({ purposes: [{ ...rent, holds: ["authorization_for_other_purpose"] }] })).toEqual(["A autorização é só para venda."]);
  });
});

it("tells the end of an authorization only in the last 7 days, and of which purpose when the other goes on", () => {
  const ending = (data: Row) => endingSoon(listing(data), "2026-12-26", "2027-01-02");
  expect(ending({ purposes: [sale] })).toEqual(["Sai do site em 31/12/2026, quando a autorização vence."]);
  expect(ending({ purposes: [{ ...sale, authorization_ends_on: "2027-06-01" }, { ...rent, authorization_ends_on: "2026-12-31" }] })).toEqual([
    "O aluguel sai do site em 31/12/2026, quando a autorização vence.",
  ]);
  expect(ending({ purposes: [{ ...sale, authorization_ends_on: "2027-01-03" }] })).toEqual([]);
  expect(ending({ is_shown: false, purposes: [sale] })).toEqual([]);
});

it.each([
  ["Peça por [seu contato].", "[seu contato]"],
  ["[Preencher aqui]", "[Preencher aqui]"],
  ["[E-mail]", "[E-mail]"],
  ["[...]", "[...]"],
  ["[aceita permuta] e [85 m²]", undefined],
  ["[cidade jardim]", undefined],
  ["[x] item", undefined],
])("finds in %s what nobody finished", (text, part) => {
  expect(unfinished(text)).toBe(part);
});

it.each([
  ["ana-exemplo", true],
  ["Ana-Exemplo", true],
  ["ana--exemplo", false],
  ["-ana", false],
  ["aná", false],
  ["12345", false],
  ["an", false],
  ["a".repeat(41), false],
])("takes the address %s: %s", (address, isValid) => {
  expect(addressSchema.safeParse({ address }).success).toBe(isValid);
});
