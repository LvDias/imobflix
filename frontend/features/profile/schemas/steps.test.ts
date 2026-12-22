import { describe, expect, it } from "vitest";
import { allTags, tagProblem, tagsSchema, toTags } from "@/components/shared/tags";
import { bankDetailsSchema, contactSchema, creciSchema, identificationSchema } from "./steps";

const messages = (result: { success: boolean; error?: { issues: { message: string }[] } }) =>
  result.error?.issues.map(({ message }) => message) ?? [];

const contact = {
  zip_code: "",
  street: "",
  number: "",
  complement: "",
  district: "",
  city: "",
  state: "",
  phones: [],
  website: "",
  social_links: [],
};
const bank = {
  bank_name: null,
  bank_branch: null,
  bank_account: null,
  bank_account_type: null,
  pix_type: "" as const,
  pix_key: null,
};

describe("step schemas", () => {
  it("accept empty steps", () => {
    const creci = { number: "", state: "", type: "", status: "", agency: "", position: "" };
    expect(messages(creciSchema.safeParse(creci))).toEqual([]);
    expect(messages(contactSchema.safeParse(contact))).toEqual([]);
    expect(messages(bankDetailsSchema.safeParse(bank))).toEqual([]);
    expect(
      messages(
        identificationSchema.safeParse({
          full_name: "",
          professional_name: "",
          document_type: "cpf",
          document: "",
        }),
      ),
    ).toEqual([]);
  });

  it.each([
    ["E-123", []],
    ["123.456/F", []],
    ["ABC", ["Número do CRECI inválido. Digite como está na sua carteira."]],
    ["12#3", ["Número do CRECI inválido. Digite como está na sua carteira."]],
    ["123456789012345678901", ["Use no máximo 20 caracteres."]],
  ])("checks the CRECI number %s", (number, expected) => {
    const rest = { state: "", type: "", status: "", agency: "", position: "" };
    expect(messages(creciSchema.safeParse({ ...rest, number }))).toEqual(expected);
  });

  it.each([
    [{ zip_code: "01310-10" }, "CEP inválido. Informe os 8 números."],
    [{ street: "a".repeat(121) }, "Use no máximo 120 caracteres."],
    [{ website: "exemplo" }, "Informe um endereço válido, como www.exemplo.com.br."],
    [{ website: "ftp://exemplo.com" }, "Informe um endereço válido, como www.exemplo.com.br."],
    [{ phones: [{ number: "(11) 9123" }] }, "Informe um telefone do Brasil com DDD."],
    [{ social_links: [{ network: "", address: "ana" }] }, "Informe a rede social."],
    [{ social_links: [{ network: "Instagram", address: "" }] }, "Informe o endereço do perfil."],
    [
      { social_links: [{ network: "Instagram", address: "ana exemplo" }] },
      "Informe o endereço ou o nome do perfil, sem espaços.",
    ],
  ])("refuses the contact %o", (change, message) => {
    expect(messages(contactSchema.safeParse({ ...contact, ...change }))).toEqual([message]);
  });

  it("accepts landlines, addresses without https and links", () => {
    expect(
      messages(
        contactSchema.safeParse({
          ...contact,
          zip_code: "01310-100",
          phones: [{ number: "(11) 3456-7890" }, { number: "(11) 91234-5678" }, { number: "" }],
          website: "www.exemplo.com.br/ana",
          social_links: [
            { network: "Instagram", address: "@ana.exemplo" },
            { network: "LinkedIn", address: "https://linkedin.com/in/ana" },
          ],
        }),
      ),
    ).toEqual([]);
  });

  it.each([
    ["cpf", "529.982.247-25", []],
    ["cpf", "529.982.247-24", ["CPF inválido. Confira os números."]],
    ["cnpj", "12.ABC.345/01DE-35", []],
    ["email", "ana@exemplo.com", []],
    ["email", "ana", ["Informe um e-mail válido, como nome@exemplo.com."]],
    ["phone", "(11) 91234-5678", []],
    ["phone", "(11) 3456-7890", ["Informe um celular do Brasil com DDD."]],
    ["random", "0193e0a0-0000-7000-8000-000000000001", []],
    ["random", "abc", ["Chave aleatória inválida. Copie do seu banco."]],
  ] as const)("checks the Pix key %s %s", (pix_type, pix_key, expected) => {
    expect(messages(bankDetailsSchema.safeParse({ ...bank, pix_type, pix_key }))).toEqual(expected);
  });
});

describe("tags", () => {
  it("keeps what was typed but not added, without repeating", () => {
    expect(allTags({ items: ["Centro"], draft: " Lapa " })).toEqual(["Centro", "Lapa"]);
    expect(allTags({ items: ["Centro"], draft: "centro" })).toEqual(["Centro"]);
    expect(allTags(toTags(["Centro"]))).toEqual(["Centro"]);
  });

  it("limits the length and the number of tags", () => {
    const full = Array.from({ length: 50 }, (_, i) => `Bairro ${i}`);
    expect(tagProblem({ items: [], draft: "a".repeat(61) })).toBe("Use no máximo 60 caracteres.");
    expect(tagProblem({ items: full, draft: "Lapa" })).toBe("Adicione no máximo 50 itens.");
    expect(messages(tagsSchema.safeParse({ items: full, draft: "" }))).toEqual([]);
  });
});
