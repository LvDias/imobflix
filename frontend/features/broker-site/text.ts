import { formatDay } from "@/components/shared/business-date";
import { formatMoney } from "@/components/shared/money";
import type { Category, Listing, ListingCard, Purpose, Site } from "./types";

export const categoryLabels: Record<Category, string> = {
  apartment: "Apartamento",
  studio: "Studio",
  flat: "Flat",
  loft: "Loft",
  penthouse: "Cobertura",
  house: "Casa",
  townhouse: "Sobrado",
  condominium_house: "Casa em condomínio",
  office: "Sala",
  store: "Loja",
  floor_slab: "Laje",
  commercial_point: "Ponto comercial",
  lot: "Lote",
  land: "Terreno",
  smallholding: "Chácara",
  country_place: "Sítio",
  farm: "Fazenda",
};

const guaranteeLabels: Record<NonNullable<Listing["rent"]>["guarantees"][number], string> = {
  deposit: "caução",
  guarantor: "fiador",
  rent_insurance: "seguro-fiança",
  capitalization_bond: "título de capitalização",
  investment_fund_shares: "cessão de quotas de fundo de investimento",
};

export const purposeTexts: Record<Purpose, string> = { sale: "à venda", rent: "para alugar" };

export const nameOf = (site: Pick<Site, "name">) => site.name ?? "Seu nome profissional";

// The registration of a company has the letter J, and no title of a person (Resolution COFECI 1.065/2007).
export function creciOf({ creci }: Pick<Site, "creci">) {
  if (!creci) return { title: "Corretor(a) de imóveis", number: "CRECI não informado" };
  const number = `CRECI-${creci.state} ${creci.number}`;
  return creci.is_company ? { number: `${number}-J` } : { title: "Corretor(a) de imóveis", number };
}

// With a space that does not break, so that "R$" stays with its number, and with cents only when there are any.
export const reais = (cents: number) => `R$\u00a0${formatMoney(cents).replace(/,00$/, "")}`;

export const count = (total: number, one: string, many: string) =>
  `${total.toLocaleString("pt-BR")} ${total === 1 ? one : many}`;
export const properties = (total: number) => count(total, "imóvel", "imóveis");

export const inWords = (items: string[], last = "e") =>
  new Intl.ListFormat("pt-BR", { type: last === "e" ? "conjunction" : "disjunction" }).format(items);

const numbers = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 4 });

export function areaText(area: string, unit: ListingCard["area_unit"]) {
  const amount = Number(area);
  return `${numbers.format(amount)} ${unit === "square_meter" ? "m²" : amount < 2 ? "hectare" : "hectares"}`;
}

export function mainNumbers(listing: ListingCard) {
  const area = listing.private_area ?? listing.total_area;
  return {
    area: area ? areaText(area, listing.area_unit) : undefined,
    bedrooms: listing.bedrooms ? count(listing.bedrooms, "quarto", "quartos") : undefined,
    suites: listing.suites ? count(listing.suites, "suíte", "suítes") : undefined,
    bathrooms: listing.bathrooms ? count(listing.bathrooms, "banheiro", "banheiros") : undefined,
    parking: listing.parking_spaces ? count(listing.parking_spaces, "vaga", "vagas") : undefined,
  };
}

const isTold = (value: unknown) => value !== null && value !== undefined;

export function detailsOf(listing: Listing) {
  const details: [string, string | false][] = [
    ["Tipo", categoryLabels[listing.category]],
    [
      "Área total",
      Boolean(listing.private_area && listing.total_area) && areaText(listing.total_area as string, listing.area_unit),
    ],
    ["Salas", isTold(listing.rooms) && String(listing.rooms)],
    ["Andares do imóvel", isTold(listing.floors) && String(listing.floors)],
    ["Ano de construção", isTold(listing.built_in) && String(listing.built_in)],
    ["Banheiro privativo", isTold(listing.private_bathroom) && (listing.private_bathroom ? "Sim" : "Não")],
    ["Mobiliado", isTold(listing.furnished) && (listing.furnished ? "Sim" : "Não")],
  ];
  return details.filter((detail): detail is [string, string] => Boolean(detail[1]));
}

export const freeFrom = (day: string, today: string) =>
  day <= today ? "Disponível já" : `Disponível em ${formatDay(day)}`;

export function guaranteesText(guarantees: NonNullable<Listing["rent"]>["guarantees"]) {
  return `Garantia: ${inWords(guarantees.map((guarantee) => guaranteeLabels[guarantee]), "ou")}`;
}
