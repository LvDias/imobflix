import type { Stage } from "@/features/customers/shared/api/use-stages";
import type { Deal } from "../api/use-deal";

type Missing = NonNullable<Deal["missing"]>;
type PersonField = Exclude<Missing["contacts"][number]["fields"][number], "restricted">;

export const dealFieldLabels = {
  property_title: "título do imóvel",
  value_cents: "valor de venda",
  fee: "honorários",
  closed_on: "data de fechamento",
  buyer: "comprador",
};

export function personFieldLabel(field: PersonField, fields: PersonField[]) {
  if (field === "address") return "endereço";
  if (field === "rg") return "RG";
  return fields.includes("rg") ? "CPF" : "CPF ou CNPJ";
}

const personFields = ["document", "rg", "address"] as const;

/** What has to be asked of who buys, before the deal is near its end. */
export function askBefore(contacts: Missing["contacts"]) {
  const labels = personFields.flatMap((field) => {
    const lacking = contacts.filter(({ fields }) => fields.includes(field));
    if (lacking.length === 0) return [];
    // Only a person lacks an RG: anybody else may be a company.
    const known = lacking.every(({ fields }) => fields.includes("rg")) ? [field, "rg" as const] : [field];
    return `do ${personFieldLabel(field, known)}`;
  });
  if (labels.length === 0) return undefined;
  const list = new Intl.ListFormat("pt-BR").format(labels);
  return `Para fechar, você vai precisar ${list} de quem compra. Peça quando a proposta for aceita.`;
}

export const countMissing = ({ deal, contacts }: Missing) =>
  deal.length + contacts.reduce((total, { fields }) => total + fields.length, 0);

export function isNearClosing(stages: Stage[] | undefined, stageId: string) {
  if (!stages) return false;
  const documentation = stages.findIndex(({ kind }) => kind === "documentation");
  return stages.findIndex(({ id }) => id === stageId) >= documentation;
}
