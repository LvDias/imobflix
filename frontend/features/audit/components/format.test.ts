import { readdirSync, readFileSync } from "node:fs";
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
    expect(["development", "developer", "floor_plan", "price_list", "development_photo"].map(entityLabel)).toEqual([
      "Empreendimento",
      "Construtora",
      "Planta",
      "Tabela de preços",
      "Imagem de empreendimento",
    ]);
  });

  it("labels the finance records and keeps the name of what it does not know", () => {
    expect(entityLabel("finance.book_access")).toBe("Acesso ao livro");
    expect(entityLabel("finance.reserve_goal")).toBe("Meta de reserva");
    expect(entityLabel("fax")).toBe("fax");
  });

  // Not the ones that the server chooses between, as the photos of a property and of a development.
  it("has a word for every record that the server writes", () => {
    const written = ["app/src", "crates"].flatMap((folder) =>
      readdirSync(`../backend/${folder}`, { recursive: true, encoding: "utf8" })
        .filter((path) => path.endsWith(".rs"))
        .flatMap((path) => {
          const [code] = readFileSync(`../backend/${folder}/${path}`, "utf8").split(/#\[cfg\(test\)\]\s*mod /);
          const finance = /text_enum!\(FinanceEntity \{([^}]*)\}/.exec(code)?.[1] ?? "";
          return [
            ...Array.from(code.matchAll(/AuditEntry::new\([^,]+,[^,]+,\s*"([\w.]+)"|let entity = "(\w+)"/g), (m) => m[1] ?? m[2]),
            ...Array.from(finance.matchAll(/"(\w+)"/g), (m) => `finance.${m[1]}`),
          ];
        }),
    );
    expect(written).toEqual(expect.arrayContaining(["contact", "departed_customer_search", "finance.book", "workspace"]));
    expect([...new Set(written)].filter((entity) => entityLabel(entity) === entity)).toEqual([]);
  });

  it("treats null and empty objects as no changes", () => {
    expect(hasChanges({})).toBe(false);
    expect(hasChanges(null)).toBe(false);
    expect(hasChanges([])).toBe(false);
    expect(hasChanges({ name: ["a", "b"] })).toBe(true);
  });
});
