const roles = { comprador: "buyer", outro_comprador: "co_buyer", vendedor: "seller" } as const;
const roleNames = { buyer: "comprador", co_buyer: "outro comprador", seller: "vendedor" };
const dealFields = { imovel: "Imóvel", valor: "Valor", comissao: "Comissão", data: "Data de hoje" };
const personFields = {
  cpf: "CPF",
  rg: "RG",
  estado_civil: "Estado civil",
  profissao: "Profissão",
  endereco: "Endereço",
  whatsapp: "WhatsApp",
  email: "E-mail",
};

type Role = (typeof roles)[keyof typeof roles];
export type DealField = { of: "deal"; key: keyof typeof dealFields; label: string };
export type PersonField = { of: "person"; key: "name" | keyof typeof personFields; role: Role; label: string };
export type TemplateField = DealField | PersonField;

const keysOf = <Shape extends object>(shape: Shape) => Object.keys(shape) as (keyof Shape)[];

const groupOf = (suffix: keyof typeof roles) => {
  const role = roles[suffix];
  return {
    title: `Do ${roleNames[role]}`,
    fields: [
      { name: suffix as string, field: { of: "person", key: "name", role, label: "Nome" } satisfies TemplateField },
      ...keysOf(personFields).map((key) => ({
        name: `${key}_${suffix}`,
        field: { of: "person", key, role, label: personFields[key] } satisfies TemplateField,
      })),
    ],
  };
};

export const fieldGroups: { title: string; fields: { name: string; field: TemplateField }[] }[] = [
  {
    title: "Do negócio",
    fields: keysOf(dealFields).map((key) => ({ name: key, field: { of: "deal", key, label: dealFields[key] } })),
  },
  ...keysOf(roles).map(groupOf),
];

const fields = new Map(fieldGroups.flatMap((group) => group.fields.map(({ name, field }) => [name, field] as const)));

const nameOf = (typed: string) => typed.trim().normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

export type TemplatePiece = { text: string; field?: TemplateField };

// Read once, over what the broker wrote. What fills it never comes back here.
export function readTemplate(text: string): TemplatePiece[] {
  return text
    .split(/(\{[^{}\n]+\})/)
    .filter(Boolean)
    .map((piece) => ({ text: piece, field: piece.startsWith("{") ? fields.get(nameOf(piece.slice(1, -1))) : undefined }));
}

const isField = (typed: string) => /^\{[^\n]+\}$/.test(typed) && fields.has(nameOf(typed.slice(1, -1)));

// Of a brace that is never closed, only the first word: nobody knows where the field was to end.
export const unknownFields = (text: string) => [
  ...new Set((text.match(/\{[^{}]*\}|\{[^\S\n]*[^\s{}]+/g) ?? []).filter((typed) => !isField(typed))),
];

export const holderOf = ({ role }: PersonField) => roleNames[role];
