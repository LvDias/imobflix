import { localDateTime, formatDay } from "@/components/shared/dates";
import { tooManyAttempts } from "@/components/shared/messages";
import { formatMoney } from "@/components/shared/money";
import { formatZipCode } from "@/components/shared/zip-code";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { brandName } from "@/lib/brand";

export { brokerText, creciText } from "@/components/shared/listing-copy/broker-text";

type Schemas = components["schemas"];
export type City = Schemas["CatalogueCityDto"];
export type Card = Schemas["CatalogueOfferCardDto"];
export type Category = Schemas["CatalogueCategoryDto"];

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

// As who asks reads them.
export const reasonLabels: Record<Schemas["AddressRequestReasonDto"], string> = {
  customer: "Tenho um cliente interessado",
  visit: "Quero marcar uma visita",
  evaluation: "Quero conhecer o imóvel antes de oferecer",
};

export const cityText = ({ name, state }: City) => `${name} (${state})`;

export const fullPrice = (cents: number) => `R$\u00a0${formatMoney(cents)}`;
export const cardPrice = (cents: number) => fullPrice(cents).replace(/,00$/, "");

const numbers = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 4 });
export function areaText(area: string, unit: Card["area_unit"]) {
  const amount = Number(area);
  return `${numbers.format(amount)} ${unit === "square_meter" ? "m²" : amount < 2 ? "hectare" : "hectares"}`;
}

const counted = (count: number | null | undefined, one: string, many: string) => count && `${count} ${count === 1 ? one : many}`;

export function mainFeatures(card: Card) {
  const area = card.private_area ?? card.total_area;
  return [
    area && areaText(area, card.area_unit),
    counted(card.bedrooms, "quarto", "quartos"),
    counted(card.parking_spaces, "vaga", "vagas"),
  ]
    .filter(Boolean)
    .join(" · ");
}

// Who asked reads this cause, which is ours. Of the others, only that it ended.
export const restoredText = `O ${brandName} voltou a uma cópia de segurança e encerrou os pedidos e os acessos.`;

// The day, in São Paulo, of an instant that the API gives.
export const dayOf = (instant: string | Date) => formatDay(localDateTime(instant).date);

export type FullAddress = Omit<Schemas["ReleasedAddressDto"], "released_until">;

export function addressLines(address: FullAddress) {
  const { block, city, complement, condominium_name, district, floor, state, street, street_number, unit, zip_code } = address;
  return [
    [street, street_number, complement].filter(Boolean).join(", "),
    [block && `Bloco ${block}`, unit && `Unidade ${unit}`, typeof floor === "number" && `Andar ${floor}`].filter(Boolean).join(", "),
    condominium_name,
    `${district}, ${cityText({ name: city, state })}`,
    zip_code && `CEP ${formatZipCode(zip_code)}`,
  ].filter((line): line is string => Boolean(line));
}

const day = 86_400;
const limitTexts = {
  list: { what: "imóveis vistos", back: "O catálogo volta em" },
  offer: { what: "imóveis abertos", back: "Volta a abrir em" },
};
export type LimitOf = keyof typeof limitTexts;

export const isLimit = (error: unknown): error is ApiError => error instanceof ApiError && error.status === 429;
export const isDailyLimit = (error: unknown) => isLimit(error) && error.detail?.code === "daily_limit_reached";

// The API says the same code for the day and for the 30 days: only the wait tells them apart.
export function limitText(error: ApiError, of: LimitOf) {
  const { retryAfter = 0 } = error;
  if (!isDailyLimit(error)) return tooManyAttempts(retryAfter);
  if (retryAfter <= day) return "Você chegou ao limite de consultas de hoje. O catálogo volta amanhã.";
  const { back, what } = limitTexts[of];
  return `Você chegou ao limite de ${what} nos últimos 30 dias. ${back} ${dayOf(new Date(Date.now() + retryAfter * 1000))}.`;
}
