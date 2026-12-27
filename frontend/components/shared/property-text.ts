import { CircleCheck, CircleOff, Clock, Handshake, KeyRound } from "lucide-react";
import type { components } from "@/lib/api/schema";
import { formatMoney } from "./money";
import type { Status } from "./status-badge";

type Schemas = components["schemas"];

export const propertyStatuses: Record<Schemas["PropertyStatusDto"], Status> = {
  available: { label: "Disponível", icon: CircleCheck, tone: "success" },
  reserved: { label: "Reservado", icon: Clock, tone: "muted" },
  sold: { label: "Vendido", icon: Handshake, tone: "muted" },
  rented: { label: "Alugado", icon: KeyRound, tone: "muted" },
  off_market: { label: "Fora do mercado", icon: CircleOff, tone: "muted" },
};

export const categoryLabels: Record<Schemas["PropertyCategoryDto"], string> = {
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

export const guaranteeLabels: Record<Schemas["PropertyGuaranteeDto"], string> = {
  deposit: "Caução",
  guarantor: "Fiador",
  rent_insurance: "Seguro-fiança",
  investment_fund_shares: "Cessão de quotas de fundo de investimento",
  capitalization_bond: "Título de capitalização",
};

export const categoryLabels: Record<Schemas["PropertyCategoryDto"], string> = {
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

export const categoryGroups: { label: string; categories: Schemas["PropertyCategoryDto"][] }[] = [
  {
    label: "Residencial",
    categories: ["apartment", "studio", "flat", "loft", "penthouse", "house", "townhouse", "condominium_house"],
  },
  { label: "Comercial", categories: ["office", "store", "floor_slab", "commercial_point"] },
  { label: "Terreno", categories: ["lot", "land"] },
  { label: "Rural", categories: ["smallholding", "country_place", "farm"] },
];

export function propertyPrices({
  purpose,
  sale_price_cents: sale,
  rent_cents: rent,
}: Pick<Schemas["PropertySummaryDto"], "purpose" | "sale_price_cents" | "rent_cents">) {
  const both = purpose === "sale_and_rent";
  return [
    ...(typeof sale === "number" ? [`${both ? "Venda: " : ""}R$ ${formatMoney(sale)}`] : []),
    ...(typeof rent === "number" ? [`${both ? "Locação: " : ""}R$ ${formatMoney(rent)} por mês`] : []),
  ];
}
