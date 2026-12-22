import type { components } from "@/lib/api/schema";

export type AuditRecord = components["schemas"]["AuditRecordDto"];

const dateFormat = new Intl.DateTimeFormat("pt-BR", {
  timeZone: "America/Sao_Paulo",
  day: "2-digit",
  month: "2-digit",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
  hourCycle: "h23",
});

export function formatDate(iso: string) {
  const p = Object.fromEntries(dateFormat.formatToParts(new Date(iso)).map((x) => [x.type, x.value]));
  return `${p.day}/${p.month}/${p.year} ${p.hour}:${p.minute}`;
}

const channelLabels: Record<string, string> = {
  web: "Web",
  mcp: "Assistente de IA",
  extension: "Extensão",
  import: "Importação",
  system: "Sistema",
};

const actionLabels: Record<string, string> = {
  created: "Criou",
  updated: "Alterou",
  deleted: "Excluiu",
  reveal: "Consultou",
  revealed: "Consultou",
};

const entityLabels: Record<string, string> = {
  "finance.book": "Livro",
  "finance.book_access": "Acesso ao livro",
  "finance.account": "Conta bancária",
  "finance.card": "Cartão",
  "finance.category": "Categoria",
  "finance.subcategory": "Subcategoria",
  "finance.opening_balance": "Saldo inicial",
  "finance.entry": "Lançamento",
  "finance.transfer": "Transferência",
  "finance.invoice_payment": "Pagamento de fatura",
  "finance.recurring_charge": "Cobrança",
  "finance.budget": "Meta",
  "finance.reserve_goal": "Meta de reserva",
  "finance.card_debt": "Dívida de cartão",
  "finance.loan": "Empréstimo",
  "finance.asset": "Bem",
  "finance.statement_import": "Importação de extrato",
  "finance.commission": "Comissão",
};

export const channelLabel = (channel: string) => channelLabels[channel] ?? channel;
export const actionLabel = (action: string) => actionLabels[action] ?? action;
export const entityLabel = (entity: string) => entityLabels[entity] ?? entity;
export const shortId = (id: string) => id.slice(0, 8);

export function hasChanges(changes: unknown) {
  if (changes === null || changes === undefined || changes === "") return false;
  return typeof changes !== "object" || Object.keys(changes).length > 0;
}
