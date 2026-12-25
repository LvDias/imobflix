import { z } from "zod";
import { formatZipCode } from "@/components/shared/zip-code";
import { isState, notAState } from "@/lib/states";
import type { Address, Property, PropertyChange } from "../../shared/api/use-properties";
import { hasField } from "../../shared/fields";
import type { Category } from "../../shared/options";
import { tooLong } from "../../shared/text";

export const pointFields = ["point_1", "point_2", "point_3"] as const;

const limits = {
  street: 200,
  number: 20,
  complement: 100,
  block: 50,
  unit: 50,
  district: 120,
  city: 120,
  condominium_name: 120,
  point_1: 120,
  point_2: 120,
  point_3: 120,
};

export type LocationValues = Record<keyof typeof limits | "zip_code" | "state", string>;

type Place = Pick<Property, "city" | "district" | "state" | "reference_points"> &
  Partial<Pick<Property, "zip_code" | "street" | "number" | "complement" | "block" | "unit" | "condominium_name">>;

export function toLocation(property: Place): LocationValues {
  const [point_1 = "", point_2 = "", point_3 = ""] = property.reference_points;
  const { city, district, state } = property;
  return {
    zip_code: formatZipCode(property.zip_code ?? ""),
    street: property.street ?? "",
    number: property.number ?? "",
    complement: property.complement ?? "",
    block: property.block ?? "",
    unit: property.unit ?? "",
    district,
    city,
    state,
    condominium_name: property.condominium_name ?? "",
    point_1,
    point_2,
    point_3,
  };
}

export const locationSchema = z.custom<LocationValues>().superRefine((values, context) => {
  const report = (field: keyof LocationValues, message: string | undefined) => {
    if (message) context.addIssue({ code: "custom", path: [field], message });
  };
  const { city, district, state, zip_code } = values;
  if (zip_code && !/^\d{5}-\d{3}$/.test(zip_code)) report("zip_code", "CEP inválido. Informe os 8 números.");
  if (!state) report("state", "Escolha o estado.");
  else if (!isState(state)) report("state", notAState);
  if (!city.trim()) report("city", "Informe a cidade.");
  if (!district.trim()) report("district", "Informe o bairro.");
  for (const field of Object.keys(limits) as (keyof typeof limits)[]) report(field, tooLong(values[field], limits[field]));
});

export const typed = (text: string) => text.trim() || null;

type AddressValues = Pick<LocationValues, "zip_code" | "street" | "number" | "complement" | "block" | "unit">;

export const toAddress = ({ zip_code, street, number, complement, block, unit }: AddressValues): Address => ({
  zip_code: typed(zip_code),
  street: typed(street),
  number: typed(number),
  complement: typed(complement),
  block: typed(block),
  unit: typed(unit),
});

// Two with the same one may be the same property. As in the API, the street only tells them apart under the single postal
// code of a town, which ends in 000: elsewhere the code already is of one street.
export function addressKey(values: AddressValues) {
  const { street, ...address } = toAddress(values);
  return JSON.stringify(address.zip_code?.endsWith("000") ? { ...address, street } : address);
}

export const toPoints = (values: LocationValues) => pointFields.map((field) => values[field].trim()).filter(Boolean);

export function toLocationChange(values: LocationValues, category: Category): PropertyChange {
  const { city, condominium_name, district, state } = values;
  return {
    ...toAddress(values),
    district: district.trim(),
    city: city.trim(),
    state,
    reference_points: toPoints(values),
    ...(hasField(category, "condominium_name") && { condominium_name: typed(condominium_name) }),
  };
}
