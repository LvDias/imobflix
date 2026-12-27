import { expect, it } from "vitest";
import { listings } from "@/e2e/broker-site-api";
import { siteLinks, whatsappLink } from "./links";
import { areaText, creciOf, detailsOf, freeFrom, guaranteesText, mainNumbers, properties, reais } from "./text";

it("writes the registration of a person with the title, and of a company with the J", () => {
  const creci = { state: "GO", number: "00000" };
  expect(creciOf({ creci: { ...creci, is_company: false } })).toEqual({ title: "Corretor(a) de imóveis", number: "CRECI-GO 00000" });
  expect(creciOf({ creci: { ...creci, is_company: true } })).toEqual({ number: "CRECI-GO 00000-J" });
});

it("keeps R$ with its number, and takes off only cents that are zero", () => {
  expect(reais(89_000_000)).toBe("R$\u00a0890.000");
  expect(reais(89_000_050)).toBe("R$\u00a0890.000,50");
});

it("counts in words", () => {
  expect(properties(1)).toBe("1 imóvel");
  expect(properties(1200)).toBe("1.200 imóveis");
  expect(areaText("350.5", "hectare")).toBe("350,5 hectares");
  expect(areaText("1.5", "hectare")).toBe("1,5 hectare");
  expect(areaText("128.00", "square_meter")).toBe("128 m²");
});

it("shows only what is known", () => {
  const [house] = listings;
  expect(detailsOf(house)).toEqual([
    ["Tipo", "Casa em condomínio"],
    ["Área total", "450 m²"],
    ["Andares do imóvel", "2"],
    ["Mobiliado", "Não"],
  ]);
  // The only area is already among the main numbers.
  expect(detailsOf({ ...house, private_area: null }).map(([name]) => name)).not.toContain("Área total");
  expect(mainNumbers({ ...house, bedrooms: 0, suites: null, private_area: null })).toMatchObject({
    area: "450 m²",
    bedrooms: undefined,
    suites: undefined,
  });
});

it("says when a rent is free and what guarantees it", () => {
  expect(freeFrom("2026-12-26", "2026-12-26")).toBe("Disponível já");
  expect(freeFrom("2027-01-15", "2026-12-26")).toBe("Disponível em 15/01/2027");
  expect(guaranteesText(["deposit", "guarantor"])).toBe("Garantia: caução ou fiador");
});

it("writes links from any base, and a conversation about the property", () => {
  expect(siteLinks("").home).toBe("/");
  expect(siteLinks("/meu-site/previa").list("rent")).toBe("/meu-site/previa/imoveis?finalidade=alugar");
  const link = whatsappLink("+55 62 99999-0000", { code: "IM-0042", isOnlyToRent: true });
  expect(link).toMatch(/^https:\/\/wa\.me\/5562999990000\?text=/);
  expect(new URL(link).searchParams.get("text")).toBe("Olá! Vi o imóvel IM-0042 para alugar no seu site.");
});
