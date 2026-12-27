import { describe, expect, it } from "vitest";
import { formatDateTime } from "@/components/shared/date-time";
import { actionLabel, channelLabel, entityLabel, hasChanges } from "./format";

describe("audit format", () => {
  it("formats dates in São Paulo time without a comma", () => {
    expect(formatDateTime("2026-12-21T17:05:00Z")).toBe("21/12/2026 14:05");
  });

  it("labels known channels and actions, passes unknown through", () => {
    expect(channelLabel("mcp")).toBe("Assistente de IA");
    expect(channelLabel("assistant")).toBe("Ajuda com IA");
    expect(channelLabel("fax")).toBe("fax");
    expect(actionLabel("created")).toBe("Criou");
    expect(actionLabel("reveal")).toBe("Consultou");
    expect(actionLabel("revealed")).toBe("Consultou");
    expect(actionLabel("consulted")).toBe("Consultou");
    expect(actionLabel("merged")).toBe("merged");
  });

  it("tells a file that was opened from one seen small, and from a number that was shown", () => {
    for (const entity of ["contact_document", "property_document", "property_rental_file", "development_file"]) {
      expect(actionLabel("revealed", null, entity)).toBe("Abriu");
      expect(actionLabel("previewed", null, entity)).toBe("Viu a prévia");
    }
    for (const entity of ["contact", "property"]) expect(actionLabel("revealed", null, entity)).toBe("Consultou");
  });

  it("says that the copy of who left went by the term, and not that somebody excluded it", () => {
    expect(actionLabel("deleted", { copy_of_who_left_erased: true })).toBe("Apagou pelo prazo");
    expect(actionLabel("deleted", { title: ["Casa", null] })).toBe("Excluiu");
    expect(actionLabel("deleted", null)).toBe("Excluiu");
  });

  it("labels the records of properties", () => {
    expect(["property", "property_photo", "property_document", "property_authorization"].map(entityLabel)).toEqual([
      "Imóvel",
      "Foto de imóvel",
      "Arquivo de imóvel",
      "Autorização para anunciar",
    ]);
    expect(["property_rental", "property_rental_file"].map(entityLabel)).toEqual([
      "Locação de imóvel",
      "Arquivo de locação",
    ]);
  });

  it("labels the departure of a person", () => expect(entityLabel("departure")).toBe("Saída da imobiliária"));

  it("labels the records of developments", () => {
    expect(["development", "developer", "floor_plan", "price_list", "development_photo", "development_file"].map(entityLabel)).toEqual([
      "Empreendimento",
      "Construtora",
      "Planta",
      "Tabela de preços",
      "Imagem de empreendimento",
      "Arquivo de empreendimento",
    ]);
  });

  it("labels the finance records and keeps the name of what it does not know", () => {
    expect(entityLabel("finance.book_access")).toBe("Acesso ao livro");
    expect(entityLabel("finance.reserve_goal")).toBe("Meta de reserva");
    expect(entityLabel("fax")).toBe("fax");
  });

  it("treats null and empty objects as no changes", () => {
    expect(hasChanges({})).toBe(false);
    expect(hasChanges(null)).toBe(false);
    expect(hasChanges([])).toBe(false);
    expect(hasChanges({ name: ["a", "b"] })).toBe(true);
  });
});
