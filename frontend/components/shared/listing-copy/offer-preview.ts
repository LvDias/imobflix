import type { components } from "@/lib/api/schema";
import { businessDate } from "@/components/shared/business-date";
import type { CopyValues } from "./copy-schema";
import type { DeskDraft } from "./holds";

type Schemas = components["schemas"];
export type Offer = Schemas["CatalogueOfferDto"];

// What the others will see of what is in the form. Field by field: what is not named here does not go. Undefined without
// a price or a ready photo, when there is no page.
export function offerOf(
  { description, photos: chosen, title }: Pick<CopyValues, "title" | "description" | "photos">,
  draft: DeskDraft,
  property: Schemas["PropertyDto"],
  { cities, creci, professional_name }: Schemas["PublicProfileDto"],
  offeredOn: string | undefined,
): Offer | undefined {
  const photos = draft.photos.flatMap(({ images, photo_id }) => {
    const photo = chosen.find((each) => each.photo_id === photo_id && each.is_chosen);
    return photo && images.length > 0 ? [{ images, caption: photo.caption.trim() || null }] : [];
  });
  const [cover] = photos;
  const { property_tax_cents: tax, property_tax_period: period, sale_price_cents: price } = property;
  if (!cover || typeof price !== "number") return undefined;
  return {
    id: draft.offer_id ?? draft.property_id,
    code: draft.code,
    title: title.trim() || draft.automatic_title,
    description: description.trim() || null,
    photos,
    cover,
    price_cents: price,
    is_reserved: property.status === "reserved",
    category: property.category,
    state: property.state,
    city: property.city,
    district: property.district,
    accepts_financing: property.accepts_financing === true,
    accepts_exchange: property.accepts_exchange === true,
    condominium_fee_cents: property.condominium_fee_cents,
    property_tax: typeof tax === "number" && period ? { amount_cents: tax, period } : null,
    private_area: property.private_area,
    total_area: property.total_area,
    area_unit: property.total_area_unit,
    bedrooms: property.bedrooms,
    suites: property.suites,
    bathrooms: property.bathrooms,
    parking_spaces: property.parking_spaces,
    rooms: property.rooms,
    floors: property.floors,
    built_in: property.built_in,
    furnished: property.furnished,
    private_bathroom: property.private_bathroom,
    captor: {
      professional_name: professional_name ?? "",
      creci: { number: creci.number ?? "", state: creci.state ?? "", is_company: creci.type === "company" },
    },
    captor_cities: cities,
    offered_on: offeredOn ?? businessDate(),
    is_mine: true,
    holds: [],
  };
}
