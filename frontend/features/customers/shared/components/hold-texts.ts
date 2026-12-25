import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];
type HeldDeal = Pick<Schemas["DealDto"], "parties"> & { hold: Schemas["DealHoldDto"] };

const list = new Intl.ListFormat("pt-BR");
// They may never have been in this deal: the API only says that somebody else leaves with it.
const outsider = "um cliente do corretor que não está neste negócio";
// The API does not say which: who ends the deal may be a colleague who does not see it.
export const propertyLeavesText = "Um imóvel do corretor também sai da imobiliária.";
export const capitalized = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

export function whoLeaves({ hold, parties }: HeldDeal) {
  const leaving = parties.filter(({ contact_id }) => hold.leaving_contact_ids.includes(contact_id));
  const inDeal = list.format(leaving.map(({ name }) => name));
  const hasOutsider = hold.leaves_outside_deal || leaving.length === 0;
  const main = parties.find(({ is_main }) => is_main) ?? parties[0];
  const mainLeaves = leaving.some(({ contact_id }) => contact_id === main?.contact_id);
  return {
    names: hasOutsider ? `${inDeal && `${inDeal} e também `}${outsider}` : inDeal,
    withDeal: hasOutsider && inDeal ? `o negócio, ${inDeal} e também ${outsider}` : `o negócio e também ${inDeal || outsider}`,
    many: leaving.length + Number(hasOutsider) > 1,
    onlyMain: mainLeaves && leaving.length === 1 && !hasOutsider,
    stays: main && !mainLeaves ? `${main.name} continua na imobiliária.` : "",
    to: hold.broker_name ? `a ${hold.broker_name}` : "ao corretor",
  };
}

// What losing or releasing takes out of the agency. Nothing when everything stays.
export function departureText(deal: HeldDeal, when: "agora" | "na hora") {
  const { customer_leaves, deal_leaves, property_leaves } = deal.hold;
  const end = `${property_leaves ? `${propertyLeavesText} ` : ""}Não dá para desfazer.`;
  const { names, withDeal, many, onlyMain, stays, to } = whoLeaves(deal);
  if (deal_leaves && customer_leaves) {
    const both = onlyMain ? "o cliente e o negócio" : withDeal;
    return {
      what: `${both} saem da imobiliária ${when} e são entregues ${to}.`,
      rest: `${onlyMain || !stays ? "" : `${stays} `}${end}`,
    };
  }
  if (deal_leaves) {
    return {
      what: `o negócio sai da imobiliária ${when} e é entregue ${to}.`,
      rest: `O cliente continua, por causa de outro negócio retido. ${end}`,
    };
  }
  if (!customer_leaves) {
    if (!property_leaves) return;
    return {
      what: `um imóvel do corretor também sai da imobiliária ${when}.`,
      rest: "O negócio e o cliente continuam. Não dá para desfazer.",
    };
  }
  return {
    what: `${names} ${many ? "saem" : "sai"} da imobiliária ${when} e ${many ? "são entregues" : "é entregue"} ${to}.`,
    rest: `O negócio continua. ${end}`,
  };
}

export function deliveredText(done: string, deal: HeldDeal) {
  const { customer_leaves, deal_leaves, property_leaves } = deal.hold;
  const property = property_leaves ? " Um imóvel do corretor também saiu da imobiliária." : "";
  if (customer_leaves) {
    const { names, many, onlyMain } = whoLeaves(deal);
    return `${done}. ${onlyMain ? "O cliente" : capitalized(names)} ${many ? "foram entregues" : "foi entregue"} ao corretor.${property}`;
  }
  return `${done}${deal_leaves ? " e entregue ao corretor. O cliente continua na imobiliária" : ""}.${property}`;
}
