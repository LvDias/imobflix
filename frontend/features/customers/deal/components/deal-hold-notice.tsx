import { HoldNotice } from "@/features/customers/shared/components/hold";
import type { Deal } from "../api/use-deal";

const names = new Intl.ListFormat("pt-BR");

function whatHappens({ hold, parties }: Deal) {
  if (!hold) return;
  const { customer_leaves, deal_leaves, leaving_contact_ids } = hold;
  const broker = hold.broker_name;
  const left = `${broker ?? "O corretor"} saiu da imobiliária`;
  const broughtAndLeft = `${broker ? `${broker}, que trouxe este cliente,` : "O corretor que trouxe este cliente"} saiu da imobiliária`;
  if (deal_leaves && customer_leaves) {
    return `${broughtAndLeft}. Se o negócio não fechar até lá, o cliente e o negócio são entregues ao corretor. Use os dados do cliente só para este negócio.`;
  }
  if (deal_leaves) {
    return `${broughtAndLeft}. Se o negócio não fechar até lá, ele é entregue ao corretor. O cliente continua, por causa de outro negócio retido.`;
  }
  if (customer_leaves) {
    const leaving = parties.filter(({ contact_id }) => leaving_contact_ids.includes(contact_id)).map(({ name }) => name);
    return `${left}. Quando o negócio terminar, ou no fim do prazo, ${names.format(leaving)} ${leaving.length > 1 ? "são entregues" : "é entregue"} ao corretor. O negócio continua na imobiliária.`;
  }
  return `${left} e pode ter comissão neste negócio. O negócio continua na imobiliária depois do prazo.`;
}

export function DealHoldNotice({ deal }: { deal: Deal }) {
  return deal.hold ? <HoldNotice until={deal.hold.until}>{whatHappens(deal)}</HoldNotice> : null;
}
