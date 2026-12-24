import { HoldNotice } from "@/features/customers/shared/components/hold";
import type { Deal } from "../api/use-deal";

const list = new Intl.ListFormat("pt-BR");

function whatHappens({ hold, parties }: Deal) {
  if (!hold) return;
  const { customer_leaves, deal_leaves, leaving_contact_ids } = hold;
  const broker = hold.broker_name;
  const left = `${broker ?? "O corretor"} saiu da imobiliária`;
  const broughtAndLeft = `${broker ? `${broker}, que trouxe este cliente,` : "O corretor que trouxe este cliente"} saiu da imobiliária`;
  const leaving = parties.filter(({ contact_id }) => leaving_contact_ids.includes(contact_id));
  // Who leaves may not be in the deal any more: the API says that somebody does, without the id.
  const leavingNames = leaving.length > 0 ? leaving.map(({ name }) => name) : ["um cliente que esteve neste negócio"];
  const main = parties.find(({ is_main }) => is_main) ?? parties[0];
  const mainLeaves = leaving.some(({ contact_id }) => contact_id === main?.contact_id);
  if (deal_leaves && customer_leaves && !(mainLeaves && leaving.length === 1)) {
    const stays = main && !mainLeaves ? ` ${main.name} continua na imobiliária.` : "";
    return `${broughtAndLeft}. Se o negócio não fechar até lá, o negócio e também ${list.format(leavingNames)} são entregues ao corretor.${stays} Use os dados do cliente só para este negócio.`;
  }
  if (deal_leaves && customer_leaves) {
    return `${broughtAndLeft}. Se o negócio não fechar até lá, o cliente e o negócio são entregues ao corretor. Use os dados do cliente só para este negócio.`;
  }
  if (deal_leaves) {
    return `${broughtAndLeft}. Se o negócio não fechar até lá, ele é entregue ao corretor. O cliente continua, por causa de outro negócio retido.`;
  }
  if (customer_leaves) {
    return `${left}. Quando o negócio terminar, ou no fim do prazo, ${list.format(leavingNames)} ${leaving.length > 1 ? "são entregues" : "é entregue"} ao corretor. O negócio continua na imobiliária.`;
  }
  return `${left} e pode ter comissão neste negócio. O negócio continua na imobiliária depois do prazo.`;
}

export function DealHoldNotice({ deal }: { deal: Deal }) {
  return deal.hold ? <HoldNotice until={deal.hold.until}>{whatHappens(deal)}</HoldNotice> : null;
}
