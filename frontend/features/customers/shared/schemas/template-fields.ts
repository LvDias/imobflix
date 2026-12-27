const roles = { comprador: "buyer", outro_comprador: "co_buyer", vendedor: "seller" } as const;
const roleNames = { buyer: "comprador", co_buyer: "outro comprador", seller: "vendedor" };
const dealFields = { imovel: "Imóvel", valor: "Valor", comissao: "Comissão", data: "Data de hoje" };
const extraFields = {
  endereco_imovel: "Endereço do imóvel",
  valor_extenso: "Valor por extenso",
  comissao_extenso: "Comissão por extenso",
};
const allDealFields = { ...dealFields, ...extraFields };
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
export type DealField = { of: "deal"; key: keyof typeof allDealFields; label: string };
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

const allGroups: { title: string; fields: { name: string; field: TemplateField }[] }[] = [
  {
    title: "Do negócio",
    fields: keysOf(allDealFields).map((key) => ({ name: key, field: { of: "deal", key, label: allDealFields[key] } })),
  },
  ...keysOf(roles).map(groupOf),
];

const isOn = ({ key }: TemplateField, hasExtra: boolean) => hasExtra || !(key in extraFields);

// `hasExtra` is CONTRACT_EXTRA_FIELDS_ENABLED: without it, the extra fields are names like any other that is not a field.
export const fieldGroups = (hasExtra = false) =>
  allGroups.map(({ title, fields }) => ({ title, fields: fields.filter(({ field }) => isOn(field, hasExtra)) }));

const fields = new Map(allGroups.flatMap((group) => group.fields.map(({ name, field }) => [name, field] as const)));

const nameOf = (typed: string) => typed.trim().normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

function fieldOf(typed: string, hasExtra: boolean) {
  const field = fields.get(nameOf(typed.slice(1, -1)));
  return field && isOn(field, hasExtra) ? field : undefined;
}

export type TemplatePiece = { text: string; field?: TemplateField };

// Read once, over what the broker wrote. What fills it never comes back here.
export function readTemplate(text: string, hasExtra = false): TemplatePiece[] {
  return text
    .split(/(\{[^{}\n]+\})/)
    .filter(Boolean)
    .map((piece) => ({ text: piece, field: piece.startsWith("{") ? fieldOf(piece, hasExtra) : undefined }));
}

const isField = (typed: string, hasExtra: boolean) => /^\{[^\n]+\}$/.test(typed) && Boolean(fieldOf(typed, hasExtra));

// Of a brace that is never closed, only the first word: nobody knows where the field was to end.
export const unknownFields = (text: string, hasExtra = false) => [
  ...new Set((text.match(/\{[^{}]*\}|\{[^\S\n]*[^\s{}]+/g) ?? []).filter((typed) => !isField(typed, hasExtra))),
];

export const holderOf = ({ role }: PersonField) => roleNames[role];
