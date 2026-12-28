import type { components } from "@/lib/api/schema";

export type AuditRecord = components["schemas"]["AuditRecordDto"];

const channelLabels: Record<string, string> = {
  web: "Web",
  mcp: "Assistente de IA",
  extension: "Extensão",
  import: "Importação",
  system: "Sistema",
  assistant: "Ajuda com IA",
};

const actionLabels: Record<string, string> = {
  created: "Criou",
  updated: "Alterou",
  deleted: "Excluiu",
  reveal: "Consultou",
  revealed: "Consultou",
  previewed: "Viu a prévia",
  consulted: "Consultou",
};

const entityLabels: Record<string, string> = {
  "finance.book": "Livro",
  "finance.book_access": "Acesso ao livro",
  "finance.account": "Conta bancária",
  "finance.account_balance": "Saldo de conta",
  "finance.account_move": "Movimentação entre contas",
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
  "finance.rental_fee": "Taxa de aluguel",
  "finance.assistant_personal_books": "Financeiro pessoal na Ajuda com IA",
  "finance.assistant_consultation": "Consulta ao financeiro",
  workspace: "Conta",
  account_export: "Arquivo de clientes e negócios",
  member: "Pessoa da conta",
  invitation: "Convite",
  subscription: "Plano",
  contact: "Cliente",
  contact_document: "Arquivo de cliente ou negócio",
  departed_customer_search: "Busca de cliente que saiu",
  deal: "Negócio",
  deal_checklist_item: "Item do checklist",
  lead: "Interesse recebido",
  lead_form: "Formulário do site",
  activity: "Contato ou comentário",
  follow_up: "Follow-up",
  stage: "Etapa do funil",
  label: "Etiqueta",
  contract_template: "Modelo de contrato",
  property: "Imóvel",
  property_photo: "Foto de imóvel",
  photo_logo: "Logo das fotos",
  property_document: "Arquivo de imóvel",
  property_authorization: "Autorização para anunciar",
  site: "Meu site",
  site_listing: "Imóvel no site",
  property_ad_text: "Texto de anúncio",
  catalogue_participation: "Participação no catálogo",
  catalogue_offer: "Imóvel no catálogo",
  catalogue_request: "Pedido de endereço",
  site_template: "Modelo do site",
  development: "Empreendimento",
  developer: "Construtora",
  floor_plan: "Planta",
  price_list: "Tabela de preços",
  unit: "Unidade",
  unit_reservation: "Reserva",
  development_photo: "Imagem de empreendimento",
  development_file: "Arquivo de empreendimento",
  property_rental: "Locação de imóvel",
  property_rental_file: "Arquivo de locação",
  departure: "Saída da imobiliária",
  assistant_consultation: "Consulta a clientes e negócios",
  "assistant.settings": "Ajuda com IA",
  "assistant.acceptance": "Aceite da Ajuda com IA",
};

export const channelLabel = (channel: string) => channelLabels[channel] ?? channel;
// What the agency kept of who left, which goes by itself: nobody excluded it.
const isByTerm = (changes: unknown) =>
  typeof changes === "object" && changes !== null && "copy_of_who_left_erased" in changes;

// A number is only shown in the page; a file opens.
const files = ["contact_document", "property_document", "property_rental_file", "development_file"];

export function actionLabel(action: string, changes?: unknown, entity = "") {
  if (isByTerm(changes)) return "Apagou pelo prazo";
  if (action === "revealed" && files.includes(entity)) return "Abriu";
  return actionLabels[action] ?? action;
}
export const entityLabel = (entity: string) => entityLabels[entity] ?? entity;
export const shortId = (id: string) => id.slice(0, 8);

export function hasChanges(changes: unknown) {
  if (changes === null || changes === undefined || changes === "") return false;
  return typeof changes !== "object" || Object.keys(changes).length > 0;
}
