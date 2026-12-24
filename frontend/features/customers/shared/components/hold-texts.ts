import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];
type HeldDeal = Pick<Schemas["DealDto"], "parties"> & { hold: Schemas["DealHoldDto"] };

const list = new Intl.ListFormat("pt-BR");
export const capitalized = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

export function whoLeaves({ hold, parties }: HeldDeal) {
  const leaving = parties.filter(({ contact_id }) => hold.leaving_contact_ids.includes(contact_id));
  const main = parties.find(({ is_main }) => is_main) ?? parties[0];
  const mainLeaves = leaving.some(({ contact_id }) => contact_id === main?.contact_id);
  return {
    // Who leaves may not be in the deal any more: the API says that somebody does, without the id.
    names: leaving.length > 0 ? list.format(leaving.map(({ name }) => name)) : "um cliente que esteve neste negócio",
    many: leaving.length > 1,
    onlyMain: mainLeaves && leaving.length === 1,
    stays: main && !mainLeaves ? `${main.name} continua na imobiliária.` : "",
    to: hold.broker_name ? `a ${hold.broker_name}` : "ao corretor",
  };
}

// What losing or releasing takes out of the agency. Nothing when everything stays.
export function departureText(deal: HeldDeal, when: "agora" | "na hora") {
  const { customer_leaves, deal_leaves } = deal.hold;
  const { names, many, onlyMain, stays, to } = whoLeaves(deal);
  if (deal_leaves && customer_leaves) {
    const both = onlyMain ? "o cliente e o negócio" : `o negócio e também ${names}`;
    return {
      what: `${both} saem da imobiliária ${when} e são entregues ${to}.`,
      rest: `${onlyMain || !stays ? "" : `${stays} `}Não dá para desfazer.`,
    };
  }
  if (deal_leaves) {
    return {
      what: `o negócio sai da imobiliária ${when} e é entregue ${to}.`,
      rest: "O cliente continua, por causa de outro negócio retido. Não dá para desfazer.",
    };
  }
  if (!customer_leaves) return;
  return {
    what: `${names} ${many ? "saem" : "sai"} da imobiliária ${when} e ${many ? "são entregues" : "é entregue"} ${to}.`,
    rest: "O negócio continua. Não dá para desfazer.",
  };
}

export function deliveredText(done: string, deal: HeldDeal) {
  const { customer_leaves, deal_leaves } = deal.hold;
  if (customer_leaves) {
    const { names, many, onlyMain } = whoLeaves(deal);
    return `${done}. ${onlyMain ? "O cliente" : capitalized(names)} ${many ? "foram entregues" : "foi entregue"} ao corretor.`;
  }
  return deal_leaves ? `${done} e entregue ao corretor. O cliente continua na imobiliária.` : `${done}.`;
}
