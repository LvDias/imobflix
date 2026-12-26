import { formatDay } from "@/features/customers/shared/components/dates";
import type { Amounts, DeparturePreview, HeldDeal } from "../api/use-departure";

export const dealName = (title: string | null | undefined) => title || "Negócio sem imóvel definido";
export const unseenDeal = "Negócio que você não acompanha mais";
export const unseenCustomer = "Cliente que você não atende mais";
// Always there, with the same words: it must not tell whether there is anything else. Only in the sheet of a customer.
// The term skips the whole person, not only the property.
export const keptForLonger = "Os dados de quem está ligado a um imóvel ou a uma locação ficam guardados por mais tempo.";

export const mayBeMore = "Pode haver outros dados que você não via. Eles também ficam na imobiliária.";

// "depois de", never "em" nor a date: an open request or a file not checked keeps the copy for longer.
export const agencyCopyText = (days: number) =>
  `Fica na imobiliária, sem aparecer nas telas, e é apagado depois de ${days} ${days === 1 ? "dia" : "dias"} da saída do cliente, menos os dados que ficam guardados por causa de um negócio fechado e os textos e arquivos de negócios com outra pessoa.`;

export function customersText(count: number) {
  if (count === 0) return "Nenhum cliente";
  return `${count} ${count === 1 ? "cliente" : "clientes"}`;
}

export const propertiesText = (count: number) => `${count} ${count === 1 ? "imóvel" : "imóveis"}`;

export const dealsText = (count: number) => `${count} ${count === 1 ? "negócio" : "negócios"}`;

export function amountsText({ customers, deals }: Amounts) {
  if (customers === 0 && deals === 0) return customersText(0);
  if (deals === 0) return customersText(customers);
  if (customers === 0) return dealsText(deals);
  return `${customersText(customers)} e ${dealsText(deals)}`;
}

// What the broker reads about themselves. "que você vê" is always written, so it tells nothing about other deals.
export const seenDealsText = (count: number) =>
  `${count === 0 ? "Nenhum negócio" : dealsText(count)} que você vê`;

export const firstOnesText = (shown: number, total: number) =>
  total > shown ? `Mostrando ${shown} de ${total}.` : undefined;

export const lowerFirst = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);

const heldText = ({ deals }: Amounts) =>
  deals === 0 ? "" : ` ${deals === 1 ? "Fica retido" : "Ficam retidos"} ${dealsText(deals)}.`;

// The two pages count the same way in the closed line of what is held.
export const heldSummary = (deals: number) => `${dealsText(deals)}. Veja quais são e por que ficam.`;

type Leaving = Pick<DeparturePreview, "goes" | "held" | "properties">;

const waitingText = ({ held }: Leaving["properties"]) =>
  held.total === 0 ? "" : ` ${held.total === 1 ? "Espera" : "Esperam"} a retenção acabar ${propertiesText(held.total)}.`;

// `documentsUntil`: only for who has no individual account to receive them. Null when the API gives no date.
export function leaveEffect({ goes, held, properties }: Leaving, documentsUntil?: string | null) {
  const { customers, deals } = goes;
  const verb = customers + deals === 1 ? "Vai" : "Vão";
  let going = `Vão com você ${customersText(customers)} e ${seenDealsText(deals)}.`;
  if (deals === 0) going = `${verb} com você ${customersText(customers)}, e nenhum negócio que você vê.`;
  if (customers === 0) going = `${verb} com você ${seenDealsText(deals)}, e nenhum cliente.`;
  if (customers + deals === 0) going = "Nenhum cliente vai com você.";
  const total = properties.goes.total;
  const taken = total === 0 ? "" : ` ${total === 1 ? "Vai" : "Vão"} com você ${propertiesText(total)}.`;
  const documents = documentsUntil
    ? ` Você não tem conta individual: crie uma até o fim do dia ${formatDay(documentsUntil)}, ou os documentos e arquivos podem ser apagados.`
    : documentsUntil === null && customers + held.customers > 0
      ? " Você não tem conta individual: os seus clientes esperam até você criar uma."
      : "";
  return `Você perde o acesso na hora. ${going}${taken}${heldText(held)}${waitingText(properties)}${documents}`;
}

export function removeEffect({ goes, held, properties }: Leaving, name: string) {
  const total = goes.customers + goes.deals;
  const going =
    total === 0 ? "Nenhum cliente sai da imobiliária." : `${total === 1 ? "Sai" : "Saem"} ${amountsText(goes)}.`;
  const homes = properties.goes.total;
  const taken = homes === 0 ? "" : ` ${homes === 1 ? "Sai" : "Saem"} da imobiliária ${propertiesText(homes)}.`;
  return `${name} perde o acesso na hora. ${going}${taken}${heldText(held)}${waitingText(properties)}`;
}

const recorded = {
  proposal: "registrou uma proposta",
  documentation: "pôs o negócio em Documentação",
};
const ending = {
  proposal: "a retirou",
  documentation: "o tirou de lá",
};

// `who`: "Você", or the name of the person who is being removed.
export function reasonText({ reason, recorded_on, ended_on, ended_as }: HeldDeal["reasons"][number], who: string) {
  if (!ended_on) return `${who} ${recorded[reason]} em ${formatDay(recorded_on)}.`;
  const how =
    ended_as === "lost"
      ? "marcou o negócio como perdido"
      : ended_as === "removed"
        ? "removeu o negócio"
        : ending[reason];
  return `${who} ${recorded[reason]} e ${how} em ${formatDay(ended_on)}, há menos de 30 dias.`;
}

export const copyErased =
  "O cadastro deste cliente já foi apagado, porque o prazo acabou. Se você concordar, a pessoa sai também dos imóveis e das autorizações.";

// Next to every day that a hold ends by its term.
export const pausedHoldText = "Enquanto a entrega está parada, a retenção não termina pelo prazo.";
