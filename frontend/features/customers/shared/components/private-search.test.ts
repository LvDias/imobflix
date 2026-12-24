import { describe, expect, it } from "vitest";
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
