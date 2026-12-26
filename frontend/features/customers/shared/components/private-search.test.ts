import { describe, expect, it } from "vitest";
import { withoutPersonalData } from "@/components/shared/private-search";
import { staysOutOfAddress } from "./private-search";

describe("staysOutOfAddress", () => {
  it.each([
    "529.982.247-25",
    "52998224725",
    "12.ABC.345/01DE-35",
    "529.982",
    "12.ABC.345/0",
    "12ABC34501DE3",
    "529.982.247-2",
    "529982247",
    "Bia 529.982.247-25",
    "62999989970",
    "5",
    "529",
    "529.9",
    "99999",
    "12ABC",
    "12.ABC.3",
    " 529",
    " 529.98",
    "Bia 529.9",
    "Bia 529.982",
    "Lote 250.000",
  ])("keeps %s out", (text) => expect(staysOutOfAddress(text)).toBe(true));

  it.each(["Bia", "bia@exemplo.com", "bia1985@exemplo.com", "Residencial 12", "62999990000", "(62) 99999-0000", "(62) 3222-1111", "+55 62 3222-1111", "+351912345678", "12 de outubro", "Apto 101", "Bia 529", "Residencial 1.500", "Casa 1.500.000", ""])(
    "lets %s in",
    (text) => expect(staysOutOfAddress(text)).toBe(false),
  );
});

describe("withoutPersonalData", () => {
  it.each([
    "62999990000",
    "(62) 99999-0000",
    "(62)99999-0000",
    "62 99999 0000",
    "62.99999.0000",
    "62-99999-0000",
    "62 9 9999-0000",
    "62 999 990 000",
    "6 2 9 9 9 9 9 0 0 0 0",
    "062 99999-0000",
    "(062) 3222-1111",
    "(62) 3222-1111",
    "6232221111",
    "62 32 22 11 11",
    "62 9999-0000",
    "+55 62 99999-0000",
    "+55 (62) 99999-0000",
    "+5562999990000",
    "55 62 99999 0000",
    "0055 62 99999-0000",
    "+351 912 345 678",
    "99999-0000",
    "99999 0000",
    "99999.0000",
    "9 9999-0000",
    "999990000",
    "999 990 000",
    "3222-1111",
    "3222 1111",
    "3222.1111",
    "32221111",
    "99999 – 0000",
    "bia@exemplo.com",
    "bia.teste+casa@exemplo.com.br",
    "bia @ exemplo.com",
    "529.982.247-25",
    "52998224725",
    "529 982 247 25",
    "529.982.247-26",
    "11.222.333/0001-81",
    "11222333000181",
    "11 222 333 0001 81",
    "12.ABC.345/01DE-35",
  ])("takes %s away, alone or in a sentence", (data) => {
    expect(withoutPersonalData(data)).toBe("");
    expect(withoutPersonalData(`Casa no Centro, ${data}`)).toBe("Casa no Centro");
    expect(withoutPersonalData(`${data} - Casa no Centro`)).toBe("Casa no Centro");
    expect(withoutPersonalData(`Casa ${data} no Centro`)).toBe("Casa no Centro");
  });

  it.each([
    ["WhatsApp: (62) 99999-0000", ""],
    ["62 99999-0000 e bia@exemplo.com", ""],
    ["(62) 99999-0000 / (62) 98888-1111", ""],
    ["CPF 529.982.247-25, tel. 62999990000", ""],
    ["Casa no Centro, CPF 529.982.247-25, e-mail: bia@exemplo.com", "Casa no Centro"],
    ["Apto 101, 99999-0000", "Apto 101"],
    ["Ap 120 m² 350.000 62 99999-0000", "Ap 120 m² 350.000"],
    ["Ap 120 350.000 62 99999-0000", "Ap 120 350.000"],
    ["Casa de R$ 350.000,00, zap 62 99999-0000, 120 m²", "Casa de R$ 350.000,00, 120 m²"],
  ])("takes every one away, with what named it: %s", (text, left) => expect(withoutPersonalData(text)).toBe(left));

  it.each([
    "Apartamento de 3 quartos, 120 m², R$ 350.000,00",
    "Casa 250 m² por 1.500.000",
    "Casa 1.500.000,00 com 3 suítes",
    "Fazenda de R$ 12.500.000",
    "Terreno 360m2 R$350000",
    "Terreno de R$ 95000000",
    "Fazenda por 25000000",
    "Lote 12, quadra 45, 12x30",
    "De 350.000 a 450.000 reais",
    "350.000 450.000",
    "Ap 120 350.000",
    "Casa 250 1500000",
    "Terreno 1250 350.000",
    "Terreno 1250 350000",
    "Terreno 950 350.000",
    "Terreno 1195 1.250.000",
    "Ap 125 3500000",
    "Área 1.250,50 m² e 2.000 m² de terreno",
    "Aluguel 2500-3500",
    "Aluguel de R$ 2.500,00 a R$ 3.500,00",
    "Entrega 2026-2027",
    "Entrega em 12/2027",
    "Rua 1015, 250, apto 1203",
    "Setor Bueno, CEP 74210-010",
    "IM-0042",
    "Contato com o Residencial Inventado, torre 2",
    "Apartamento e casa",
    "",
  ])("cuts nothing of %s", (text) => expect(withoutPersonalData(text)).toBe(text));
});
