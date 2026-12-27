import { describe, expect, it } from "vitest";
import { bia as biaContact } from "@/features/customers/contacts/components/test-support";
import { fieldGroups, unknownFields } from "@/features/customers/shared/schemas/template-fields";
import { contactsToRead, fillTemplate, numbersToReveal, revealKey, type Contact, type Filling } from "./fill-template";
import { bia, caio, openDeal } from "./test-support";

const buyer = openDeal.parties[0];
const seller = openDeal.parties[1];
const contactOf = (party: typeof buyer, change: Partial<Contact> = {}): Contact => ({
  ...biaContact,
  id: party.contact_id,
  name: party.name,
  ...change,
});
const filling = (change: Partial<Filling> = {}): Filling => ({
  deal: openDeal,
  contacts: new Map([
    [bia.contact_id, contactOf(buyer)],
    [caio.contact_id, contactOf(seller)],
  ]),
  revealed: {},
  canSeeDocuments: true,
  today: "2026-12-27",
  ...change,
});
const fill = (text: string, change?: Partial<Filling>) =>
  fillTemplate(text, filling(change))
    .map((piece) => piece.text)
    .join("");

describe("fields", () => {
  it("fills the deal and each person, whatever the capital letters, accents and spaces around", () => {
    expect(fill("{imovel}, R$: {valor}, {COMISSÃO}, { data }")).toBe(
      "Apartamento Exemplo, R$: R$ 350.000,00, R$ 9.100,00, 27/12/2026",
    );
    expect(fill("{Comprador} {estado_civil_comprador} {profissão_comprador} {whatsapp_vendedor} {email_vendedor}")).toBe(
      "Bia Inventada Casado(a) Arquiteta (62) 99999-0000 bia@exemplo.com",
    );
    expect(fill("{endereco_comprador}")).toBe("Rua Exemplo, 10, Centro, Goiânia/GO, CEP 74000-000");
  });

  it("puts several people of one role in the order of the deal", () => {
    const people = ["Ana", "Bia", "Caio"].map((name) => ({ ...buyer, contact_id: name, name }));
    const parties = (total: number) => ({ deal: { ...openDeal, parties: people.slice(0, total) } });
    expect(fill("{comprador}", parties(2))).toBe("Ana e Bia");
    expect(fill("{comprador}", parties(3))).toBe("Ana, Bia e Caio");
  });

  it("offers no field that it does not fill", () => {
    const names = fieldGroups.flatMap(({ fields }) => fields.map(({ name }) => `{${name}}`));
    expect(names).toHaveLength(28);
    expect(unknownFields(names.join(" "))).toEqual([]);
  });

  it("names what is not a field, once, and leaves it as it was written", () => {
    expect(unknownFields("{xpto} {comprador} {xpto} {constructor} {} {a\nb}")).toEqual(["{xpto}", "{constructor}", "{}", "{a\nb}"]);
    expect(unknownFields("{{comprador}} {comprador\n}")).toEqual(["{comprador\n}"]);
    expect(unknownFields("{comprador, CPF {cpf_comprador}, { valorx e {{comprador}}")).toEqual(["{comprador,", "{ valorx"]);
    expect(fill("{xpto} {} {{comprador}}")).toBe("{xpto} {} {Bia Inventada}");
  });
});

describe("what is missing", () => {
  it("marks it and never invents a value", () => {
    const empty = { property_title: null, value_cents: null, fee: null, parties: [seller] };
    const contacts = new Map([[caio.contact_id, contactOf(seller, { rg: null, document: null, marital_status: null })]]);
    expect(fill("{imovel}|{valor}|{comissao}|{comprador}|{cpf_comprador}", { deal: empty })).toBe(
      "________ [falta: Imóvel]|________ [falta: Valor]|________ [falta: Comissão]|________ [falta: Nome do comprador]|________ [falta: CPF do comprador]",
    );
    expect(fill("{rg_vendedor}|{cpf_vendedor}|{estado_civil_vendedor}", { contacts })).toBe(
      "________ [falta: RG de Caio Teste]|________ [falta: CPF de Caio Teste]|________ [falta: Estado civil de Caio Teste]",
    );
  });

  it.each(["zip_code", "street", "number", "district", "city", "state"] as const)("takes an address without %s as missing", (part) => {
    const contacts = new Map([[bia.contact_id, { ...contactOf(buyer), [part]: null }]]);
    expect(fill("{endereco_comprador}", { contacts })).toBe("________ [falta: Endereço de Bia Inventada]");
  });

  it.each([
    ["was anonymized", { ...buyer, name: "Pessoa removida", whatsapp: null }],
    ["left the agency with the broker", { ...buyer, left_on: "2026-12-20" }],
  ])("counts who %s as missing, and reads nothing of them", (_which, party) => {
    const deal = { ...openDeal, parties: [party] };
    const text = "{comprador} {whatsapp_comprador} {rg_comprador}";
    expect(fill(text, { deal })).toBe(
      "________ [falta: Nome do comprador] ________ [falta: WhatsApp do comprador] ________ [falta: RG do comprador]",
    );
    expect(contactsToRead(text, deal)).toEqual([]);
    expect(numbersToReveal(text, filling({ deal }))).toEqual([]);
  });
});

describe("protected numbers", () => {
  const text = "{cpf_comprador} {rg_comprador}";

  it("stay blank and marked until each one is shown", () => {
    expect(fill(text)).toBe("________ [não mostrado: CPF de Bia Inventada] ________ [não mostrado: RG de Bia Inventada]");
    const revealed = { [revealKey(contactOf(buyer), "cpf")]: "52998224725" };
    expect(fill(text, { revealed })).toBe("529.982.247-25 ________ [não mostrado: RG de Bia Inventada]");
    expect(fillTemplate(text, filling({ revealed }))[0].is).toBe("revealed");
  });

  it("hide again when the customer changed after they were shown", () => {
    const revealed = { [revealKey(contactOf(buyer), "cpf")]: "52998224725" };
    const contacts = new Map([[bia.contact_id, contactOf(buyer, { version: biaContact.version + 1 })]]);
    expect(fill("{cpf_comprador}", { revealed, contacts })).toBe("________ [não mostrado: CPF de Bia Inventada]");
  });

  it("are asked once for each customer, with the name of the document of a company", () => {
    const contacts = new Map([[bia.contact_id, contactOf(buyer, { document: { type: "cnpj", ending: "81" }, rg: null })]]);
    expect(numbersToReveal(`${text} {cpf_comprador}`, filling({ contacts }))).toEqual([
      { id: revealKey(contactOf(buyer), "cpf"), contactId: bia.contact_id, key: "cpf", label: "CNPJ de Bia Inventada" },
    ]);
  });

  it("are neither offered nor filled without the permission", () => {
    const revealed = { [revealKey(contactOf(buyer), "cpf")]: "52998224725" };
    expect(fill("{cpf_comprador}", { canSeeDocuments: false, revealed })).toBe("________ [sem acesso: CPF de Bia Inventada]");
    expect(numbersToReveal(text, filling({ canSeeDocuments: false }))).toEqual([]);
  });
});

describe("a customer that this person may not see in full", () => {
  const text = "{vendedor} {whatsapp_vendedor} {rg_vendedor} {profissao_vendedor}";
  const seen = "Caio Teste (62) 99999-0000 ________ [sem acesso: RG de Caio Teste] ________ [sem acesso: Profissão de Caio Teste]";

  it("gives only what the deal shows, and is not even read", () => {
    const deal = { ...openDeal, parties: [buyer, { ...seller, access: "deal" as const }] };
    expect(contactsToRead(text, deal)).toEqual([]);
    expect(fill(text, { deal })).toBe(seen);
    expect(numbersToReveal(text, filling({ deal }))).toEqual([]);
  });

  it("is the same when the API refuses the customer", () => {
    const contacts = new Map([[caio.contact_id, null]]);
    expect(contactsToRead(text, openDeal)).toEqual([caio.contact_id]);
    expect(fill(text, { contacts })).toBe(seen);
    expect(numbersToReveal(text, filling({ contacts }))).toEqual([]);
  });
});

it("never reads what a person typed as a field", () => {
  const deal = {
    ...openDeal,
    property_title: "{comprador} $& $1",
    parties: [{ ...buyer, name: "{valor}" }, { ...seller, name: "<b>Caio</b>" }],
  };
  expect(fill("{comprador}, {vendedor}, {imovel}", { deal })).toBe("{valor}, <b>Caio</b>, {comprador} $& $1");
  expect(fill("{{comprador}}", { deal })).toBe("{{valor}}");
});
