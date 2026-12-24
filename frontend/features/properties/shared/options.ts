import { CircleCheck, CircleOff, Clock, Handshake, KeyRound } from "lucide-react";
import type { Status } from "@/components/shared/status-badge";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type Purpose = Schemas["PropertyPurposeDto"];
export type PriceKind = Schemas["PropertyPriceKindDto"];
export type Category = Schemas["PropertyCategoryDto"];
export type PropertyStatus = Schemas["PropertyStatusDto"];
export type Guarantee = Schemas["PropertyGuaranteeDto"];

export const purposeLabels: Record<Purpose, string> = {
  sale: "Venda",
  rent: "Locação",
  sale_and_rent: "Venda e locação",
};

export const priceKindLabels: Record<PriceKind, string> = { sale: "Venda", rent: "Locação" };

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

export const categoryGroups: { label: string; categories: Category[] }[] = [
  {
    label: "Residencial",
    categories: ["apartment", "studio", "flat", "loft", "penthouse", "house", "townhouse", "condominium_house"],
  },
  { label: "Comercial", categories: ["office", "store", "floor_slab", "commercial_point"] },
  { label: "Terreno", categories: ["lot", "land"] },
  { label: "Rural", categories: ["smallholding", "country_place", "farm"] },
];

export const statuses: Record<PropertyStatus, Status> = {
  available: { label: "Disponível", icon: CircleCheck, tone: "success" },
  reserved: { label: "Reservado", icon: Clock, tone: "muted" },
  sold: { label: "Vendido", icon: Handshake, tone: "muted" },
  rented: { label: "Alugado", icon: KeyRound, tone: "muted" },
  off_market: { label: "Fora do mercado", icon: CircleOff, tone: "muted" },
};

export const guaranteeLabels: Record<Guarantee, string> = {
  deposit: "Caução",
  guarantor: "Fiador",
  rent_insurance: "Seguro-fiança",
  investment_fund_shares: "Cessão de quotas de fundo de investimento",
  capitalization_bond: "Título de capitalização",
};

export const keysOf = <Key extends string>(labels: Record<Key, unknown>) => Object.keys(labels) as Key[];

export const hasSale = (purpose: Purpose) => purpose !== "rent";
export const hasRent = (purpose: Purpose) => purpose !== "sale";
