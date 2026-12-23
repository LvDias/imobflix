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

export const countMissing = ({ deal, contacts }: Missing) =>
  deal.length + contacts.reduce((total, { fields }) => total + fields.length, 0);

export function isNearClosing(stages: Stage[] | undefined, stageId: string) {
  if (!stages) return false;
  const documentation = stages.findIndex(({ kind }) => kind === "documentation");
  return stages.findIndex(({ id }) => id === stageId) >= documentation;
}
