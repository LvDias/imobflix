import { businessDate, isValidDate } from "@/components/shared/business-date";
import { entryGroups, type EntryGroup } from "../shared/amounts";
import type { Entry } from "../shared/api/entry-invoice";
import type { Catalog } from "../shared/api/use-catalog";
import { entryStatuses } from "../shared/statuses";
import type { EntryQuery, EntryStatus, Frequency, PaymentMethod } from "./api/entries";

export const groupNames = Object.keys(entryGroups) as EntryGroup[];

export const typeOptions = (["expense", "income", "investment", "redemption", "contribution", "withdrawal"] as const).map(
  (group) => ({ value: group, label: entryGroups[group].label }),
);

const statusNames = Object.keys(entryStatuses) as EntryStatus[];
export const statusOptions = statusNames.map((status) => ({ value: status, label: entryStatuses[status].label }));
export const cardStatusOptions = statusOptions.filter(({ value }) => value !== "settled");

export const methods: { value: PaymentMethod; label: string; slug: string }[] = [
  { value: "pix", label: "Pix", slug: "pix" },
  { value: "boleto", label: "Boleto", slug: "boleto" },
  { value: "transfer", label: "Transferência", slug: "transferencia" },
  { value: "credit_card", label: "Cartão de crédito", slug: "cartao-de-credito" },
  { value: "debit_card", label: "Cartão de débito", slug: "cartao-de-debito" },
  { value: "cash", label: "Dinheiro", slug: "dinheiro" },
  { value: "other", label: "Outro", slug: "outro" },
];

export const frequencies: { value: Frequency; label: string }[] = [
  { value: "once", label: "Única" },
  { value: "monthly", label: "Mensal" },
  { value: "yearly", label: "Anual" },
];

export const groupFilters = [
  ...groupNames.map((group) => ({ value: entryGroups[group].slug, label: entryGroups[group].label, groups: [group] })),
  { value: "receita,gasto", label: "Receitas e gastos", groups: ["income", "expense"] as EntryGroup[] },
  {
    value: "investimento,resgate",
    label: "Investimentos e resgates",
    groups: ["investment", "redemption"] as EntryGroup[],
  },
];

export const statusFilters: { value: string; label: string; status: EntryQuery["status"] }[] = [
  { value: "efetivado", label: "Efetivado", status: "settled" },
  { value: "aguardando", label: "Aguardando", status: "pending" },
  { value: "cancelado", label: "Cancelado", status: "cancelled" },
  { value: "contados", label: "Efetivado e Aguardando", status: "counted" },
];

const accountPrefix = "conta-";
const cardPrefix = "cartao-";
const after = (prefix: string, source: string) => (source.startsWith(prefix) ? source.slice(prefix.length) : null);

export const accountSource = (id: string) => accountPrefix + id;
export const cardSource = (id: string) => cardPrefix + id;
export const accountIn = (source: string) => after(accountPrefix, source);
export const cardIn = (source: string) => after(cardPrefix, source);

export function sourceOf({ account, card }: Pick<Entry, "account" | "card">) {
  if (card) return cardSource(card.id);
  return account ? accountSource(account.id) : "";
}

export function statusFor({ status, date, source }: { status: EntryStatus | ""; date: string; source: string }): EntryStatus {
  if (cardIn(source)) return status === "cancelled" ? "cancelled" : "pending";
  return status || (isValidDate(date) && date > businessDate() ? "pending" : "settled");
}

export const subcategoriesOf = (catalog: Catalog, category: string) =>
  catalog.subcategories.filter((subcategory) => !subcategory.category || subcategory.category === category);

export function withCurrent<Record extends { id: string; name: string }>(
  records: Record[],
  current: { id: string; name: string } | null | undefined,
) {
  return !current || records.some(({ id }) => id === current.id) ? records : [...records, current];
}

export const isPersonalMoney = ({ origin, payment_method }: Entry) => origin === "transfer" && payment_method === "other";

export function marksOf(entry: Entry) {
  const { origin, transfer_id, invoice_payment_id } = entry;
  return [
    transfer_id && (isPersonalMoney(entry) ? "Gasto pessoal" : "Transferência"),
    invoice_payment_id && "Fatura paga",
    origin === "commission" && "Comissão",
    origin === "charge" && "Cobrança",
    origin === "statement" && "Importado",
  ].filter((mark) => typeof mark === "string");
}
