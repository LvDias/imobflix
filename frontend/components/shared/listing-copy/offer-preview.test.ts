import { expect, it } from "vitest";
import { draft } from "@/features/catalogue/offer/components/test-support";
import { flat } from "@/features/properties/shared/test-support";
import type { components } from "@/lib/api/schema";
import { copyValues } from "./copy-schema";
import { offerOf } from "./offer-preview";

type Schemas = components["schemas"];

const mark = "MARCADO";
const copy = copyValues({ ...draft(), title: "Título da cópia" });
const profile: Schemas["PublicProfileDto"] = {
  professional_name: "Ana Exemplo",
  presentation: mark,
  photo_url: mark,
  creci: { number: "00000", state: "GO", type: "company", status: mark },
  cities: ["Goiânia"],
  neighborhoods: [mark],
  specialties: [mark],
  languages: [mark],
};
const property: Schemas["PropertyDto"] = {
  ...flat,
  purpose: "sale_and_rent",
  rent_cents: 987_654_321,
  floor: 987_654_321,
  title: mark,
  automatic_title: mark,
  description: mark,
  private_notes: mark,
  street: mark,
  number: mark,
  complement: mark,
  block: mark,
  unit: mark,
  zip_code: mark,
  condominium_name: mark,
  reference_points: [mark],
};

it("gives the preview nothing that stays with the captor", () => {
  const offer = offerOf(copy, draft(), property, profile, undefined);
  expect(offer).toMatchObject({ title: "Título da cópia", district: "Setor Bueno", price_cents: 65_000_000 });
  expect(offer?.captor.creci).toEqual({ number: "00000", state: "GO", is_company: true });
  expect(JSON.stringify(offer)).not.toMatch(/MARCADO|987654321|sale_and_rent/);
});

it("shows only the chosen photos, with their captions, and the first is the cover", () => {
  const photos = copy.photos.map((photo, index) => ({ ...photo, is_chosen: index === 1, caption: " Varanda " }));
  const offer = offerOf({ ...copy, photos }, draft(), property, profile, "2026-12-20");
  expect(offer?.photos).toEqual([{ images: draft().photos[1].images, caption: "Varanda" }]);
  expect(offer?.cover).toEqual(offer?.photos[0]);
  expect(offer?.offered_on).toBe("2026-12-20");
});

it("has no page without a price or a chosen photo", () => {
  const none = copy.photos.map((photo) => ({ ...photo, is_chosen: false }));
  expect(offerOf({ ...copy, photos: none }, draft(), property, profile, undefined)).toBeUndefined();
  expect(offerOf(copy, draft(), { ...property, sale_price_cents: null }, profile, undefined)).toBeUndefined();
});
