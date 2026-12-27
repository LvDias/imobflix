import type { components } from "@/lib/api/schema";
import { templates } from "./site-templates-looks";

type Schemas = components["schemas"];
type Card = Schemas["SiteListingCardDto"];
type Listing = Schemas["SiteListingDto"];
type Site = Schemas["SiteDto"];

// Invented people and properties. The address of the site says what it has, as in `sites` below.
const photo = (code: string, place: number, caption?: string): Schemas["SitePhotoDto"] => ({
  caption,
  images: [320, 640, 1200].map((width) => ({
    url: `/api/public/site-photos/${code}-${place}/${width}`,
    width,
    height: (width * 3) / 4,
  })),
});

type Example = Partial<Listing> & Pick<Listing, "code" | "title" | "category" | "district"> & { sells?: number; rents?: number };

const words = (text: string) =>
  text
    .normalize("NFD")
    .replace(/[^\p{Letter}\d ]/gu, "")
    .toLowerCase()
    .replaceAll(" ", "-");

const example = ({ sells, rents, ...given }: Example): Listing => {
  const photos = given.photos ?? [
    photo(given.code, 0, "Fachada"),
    ...["Sala", "Cozinha", "Quarto", "Varanda", "Banheiro"].map((caption, index) => photo(given.code, index + 1, caption)),
  ];
  return {
    area_unit: "square_meter",
    city: "Goiânia",
    state: "GO",
    is_reserved: false,
    slug: `${words(given.title)}-${given.code.toLowerCase()}`,
    sale: sells ? { price_cents: sells * 100, accepts_financing: true, accepts_exchange: false } : null,
    rent: rents ? { rent_cents: rents * 100, available_from: null, guarantees: [] } : null,
    published_at: "2026-12-22T12:00:00Z",
    changed_at: "2026-12-22T12:00:00Z",
    similar: [],
    photos,
    cover: photos[0],
    ...given,
  };
};

const home = { bedrooms: 3, suites: 1, bathrooms: 2, parking_spaces: 2 };

export const listings: Listing[] = [
  example({
    ...home, code: "IM-0057", title: "Casa de dois andares com piscina e quatro suítes", category: "condominium_house",
    district: "Jardim Goiás", sells: 2_150_000, private_area: "312", total_area: "450", bedrooms: 4, suites: 4, bathrooms: 6,
    parking_spaces: 4, floors: 2, furnished: false, condominium_fee_cents: 115_000,
    property_tax: { amount_cents: 680_000, period: "yearly" }, published_at: "2026-12-20T12:00:00Z",
    description:
      "Casa pensada para receber: a sala, a cozinha e a piscina ficam no mesmo nível.\n\nO condomínio tem portaria dia e noite.",
  }),
  example({
    ...home, code: "IM-0042", title: "Apartamento de 3 suítes com varanda e vista aberta", category: "apartment",
    district: "Setor Bueno", private_area: "128", suites: 3, bathrooms: 4,
    sale: { price_cents: 89_000_000, accepts_financing: true, accepts_exchange: true },
    rent: { rent_cents: 480_000, available_from: "2027-01-15", guarantees: ["deposit", "guarantor", "rent_insurance"] },
    condominium_fee_cents: 78_000, property_tax: { amount_cents: 235_050, period: "yearly" },
    description: "Os três quartos são suítes, e a sala abre para uma varanda.",
  }),
  example({
    code: "IM-0031", title: "Apartamento em prédio art déco reformado", category: "apartment", district: "Setor Central",
    sells: 385_000, private_area: "92", bedrooms: 2, bathrooms: 1,
  }),
  example({
    ...home, code: "IM-0063", title: "Casa térrea com quintal e ipê roxo", category: "house", district: "Setor Sul",
    sells: 1_280_000, private_area: "210", bedrooms: 4, parking_spaces: 3,
  }),
  example({
    ...home, code: "IM-0070", title: "Apartamento de andar inteiro com três vagas", category: "apartment",
    district: "Setor Marista", sells: 1_490_000, private_area: "186", parking_spaces: 3, is_reserved: true,
  }),
  example({
    code: "IM-0102", title: "Apartamento mobiliado de 2 quartos", category: "apartment", district: "Setor Bueno",
    rents: 3_400, private_area: "84", bedrooms: 2, parking_spaces: 1, furnished: true, photos: [photo("IM-0102", 0)],
  }),
  ...Array.from({ length: 9 }, (_, index) =>
    example({
      ...home, code: `IM-02${String(index).padStart(2, "0")}`, title: `Casa de 3 quartos número ${index + 1}`,
      category: "house", district: index % 2 ? "Setor Oeste" : "Jardim América", sells: 545_000 + index * 10_000,
      private_area: "118",
    }),
  ),
];

// Criterion 71: the amounts that take the least and the most room.
const longPrices: Listing[] = [
  example({ code: "IM-0301", title: "Casa com muitos números um", category: "house", district: "Setor Sul", sells: 1_111_111 }),
  example({ code: "IM-0302", title: "Fazenda com sede", category: "farm", area_unit: "hectare", total_area: "350.5", district: "Zona Rural", sale: { price_cents: 1_889_035_055, accepts_financing: false, accepts_exchange: false } }),
  example({ code: "IM-0303", title: "Loja de esquina", category: "store", district: "Setor Marista", rents: 24_700 }),
  example({ code: "IM-0304", title: "Casa para morar ou investir", category: "house", district: "Setor Sul", sale: { price_cents: 1_889_035_055, accepts_financing: false, accepts_exchange: false }, rents: 24_700 }),
];

const accents = ["black", "gray", "red", "orange", "mustard", "green", "blue", "purple", "pink"] as const;

const asCard = (listing: Listing): Card => {
  const card: Partial<Listing> = { ...listing };
  delete card.similar;
  delete card.photos;
  delete card.description;
  return card as Card;
};

const inPurpose = (all: Listing[], purpose: "sale" | "rent") => all.filter((listing) => listing[purpose]);

const purposesOf = (all: Listing[]) =>
  (["sale", "rent"] as const)
    .map((purpose) => ({ purpose, count: inPurpose(all, purpose).length }))
    .filter(({ count }) => count > 0);

const base: Omit<Site, "address" | "look"> = {
  name: "Ana Exemplo",
  creci: { state: "GO", number: "00000", is_company: false },
  accent: "green",
  headline: "Encontro com você a casa certa em Goiânia, sem pressa e sem visita à toa.",
  presentation: "Trabalho com compra, venda e aluguel de imóveis em Goiânia.\n\nTambém explico cada documento em linguagem simples.",
  cities: ["Goiânia", "Aparecida de Goiânia"],
  neighborhoods: ["Setor Bueno", "Setor Marista", "Setor Oeste", "Jardim Goiás", "Setor Sul", "Jardim América", "Setor Central", "Setor Universitário"],
  specialties: ["Apartamentos para famílias", "Casas em condomínio"],
  languages: ["Português", "Espanhol"],
  portrait: [160, 480].map((width) => ({ url: `/api/public/site-portraits/ana/${width}`, width, height: width })),
  whatsapp: "5562999990000",
  form: {
    consent_version: 3,
    consent_text:
      "Autorizo Ana Exemplo a guardar os dados deste formulário, inclusive no sistema Imobflix, para falar comigo sobre imóveis por WhatsApp, telefone ou e-mail. Posso pedir a exclusão a qualquer momento por contato@exemplo.com.br.",
  },
  highlights: { are_chosen: true, listings: [] },
  purposes: [],
  total: 0,
};

const firstCover = { images: listings[0].cover.images, listing: { title: listings[0].title, slug: listings[0].slug } };
const ownPhoto = { images: base.portrait, listing: null };
const pictures = { portrait: ownPhoto, first_highlight: firstCover };
const seen = (picture?: Schemas["SitePictureSourceDto"] | null): Site["look"]["opening"]["picture"] => {
  if (!picture) return null;
  if (picture.source !== "photo") return pictures[picture.source];
  // The key of the examples is "IM-0042-0".
  const from = listings.find(({ code }) => picture.key.startsWith(`${code}-`));
  return from ? { images: photo(from.code, Number(picture.key.split("-").at(-1))).images, listing: { title: from.title, slug: from.slug } } : null;
};
// As the API answers when nothing of the template is missing.
const shownLook = (look: Schemas["SiteArrangementDto"]): Site["look"] => ({
  opening: { size: look.opening.size, picture: seen(look.opening.picture) },
  home: look.home.map((part) => (part.block === "highlights" ? { block: part.block, size: part.size } : part)),
  contact_page: { picture: seen(look.contact_page.picture) },
});
const looks = Object.fromEntries(templates.map(({ look }): [string, Site["look"]] => [String(look.from.ready), shownLook(look)]));

const sites: Record<string, { listings: Listing[]; site?: Partial<Site> }> = {
  "ana-exemplo": { listings },
  "precos-longos": { listings: longPrices },
  "sem-imovel": { listings: [], site: { headline: null, portrait: [] } },
  "um-imovel": { listings: listings.slice(0, 1), site: { highlights: { are_chosen: false, listings: [] } } },
  "so-venda": { listings: listings.filter(({ rent }) => !rent) },
  "so-whatsapp": { listings, site: { form: null } },
  "sem-whatsapp": { listings, site: { whatsapp: null } },
  ...Object.fromEntries(Object.entries(looks).map(([key, look]) => [`modelo-${key}`, { listings, site: { look } }])),
  ...Object.fromEntries(
    Object.entries(looks).flatMap(([key, look]) =>
      accents.map((accent) => [`modelo-${key}-${accent}`, { listings, site: { look, accent } }]),
    ),
  ),
  empresa: { listings, site: { name: "Exemplo Imóveis Ltda", creci: { state: "GO", number: "00000", is_company: true } } },
  ...Object.fromEntries(accents.map((accent) => [`cor-${accent}`, { listings, site: { accent } }])),
};

const missing = { status: 404, body: { error: { code: "not_found", message: "Não encontrado." } } };

const counted = <Name extends string>(names: Name[]) =>
  [...new Set(names)].map((name) => ({ name, count: names.filter((other) => other === name).length }));

function pageOf(all: Listing[], query: URLSearchParams): Schemas["SiteListingPageResponse"] {
  const purposes = purposesOf(all);
  const purpose = (query.get("purpose") as "sale" | "rent" | null) ?? purposes[0]?.purpose ?? "sale";
  const priceOf = (listing: Listing) => (purpose === "sale" ? listing.sale?.price_cents : listing.rent?.rent_cents) ?? 0;
  const least = (name: string) => Number(query.get(name) ?? 0);
  const whole = inPurpose(all, purpose);
  const found = whole
    .filter(({ category }) => category === (query.get("category") ?? category))
    .filter(({ city }) => city === (query.get("city") ?? city))
    .filter(({ district }) => district === (query.get("district") ?? district))
    .filter((listing) => priceOf(listing) >= least("min_price_cents"))
    .filter((listing) => priceOf(listing) <= Number(query.get("max_price_cents") ?? Infinity))
    .filter(({ bedrooms }) => (bedrooms ?? 0) >= least("min_bedrooms"))
    .filter(({ parking_spaces: spaces }) => (spaces ?? 0) >= least("min_parking_spaces"));
  if (query.get("sort") === "price_asc") found.sort((a, b) => priceOf(a) - priceOf(b));
  if (query.get("sort") === "price_desc") found.sort((a, b) => priceOf(b) - priceOf(a));
  const page = Number(query.get("page") ?? 1);
  return {
    data: found.slice((page - 1) * 12, page * 12).map(asCard),
    meta: { page, per_page: 12, total: found.length },
    purpose,
    purposes,
    facets: {
      categories: counted(whole.map(({ category }) => category)).map(({ name, count }) => ({ category: name, count })),
      cities: counted(whole.map(({ city }) => city)),
      districts: counted(whole.map(({ district }) => district)),
    },
  };
}

export function answerOf({ pathname, searchParams }: URL): { status: number; body: unknown } {
  const [address, area, code] = (pathname.split("/api/public/sites/")[1] ?? "").split("/").map(decodeURIComponent);
  if (address === "fora-do-ar") return { status: 500, body: { error: { code: "internal", message: "Erro" } } };
  if (address === "muitos-acessos") return { status: 429, body: { error: { code: "rate_limited", message: "Espere" } } };
  if (!Object.hasOwn(sites, address)) return missing;
  const { listings: all, site } = sites[address];
  if (area === "listings" && code) {
    const listing = all.find((item) => item.code === code);
    if (!listing) return missing;
    const similar = all.filter((item) => item !== listing && item.district === listing.district).slice(0, 3);
    return { status: 200, body: { data: { ...listing, similar: similar.map(asCard) } } };
  }
  if (area === "listings") return { status: 200, body: pageOf(all, searchParams) };
  // What `proxy.ts` asks before a page starts. Any words before the code will do here.
  if (area === "resolution") {
    const [, slug] = /^\/imoveis\/(.+)$/.exec(searchParams.get("path") ?? "") ?? [];
    const isFound = !slug || all.some((item) => slug.toUpperCase().endsWith(item.code));
    const data: Schemas["SiteResolutionDto"] = { outcome: isFound ? "found" : "not_found", is_indexed: false, path: null };
    return { status: 200, body: { data } };
  }
  const { highlights, look, ...rest } = { ...base, look: looks.showcase, ...site };
  const data: Site = {
    look,
    ...rest,
    address,
    total: all.length,
    purposes: purposesOf(all),
    highlights: { are_chosen: highlights.are_chosen && all.length > 0, listings: all.slice(0, look === looks.portrait ? 3 : 6).map(asCard) },
  };
  return { status: 200, body: { data } };
}

/** The first example, in an own arrangement or in one that is still being made. */
export function siteIn({ look, accent }: Schemas["PreviewSiteDraftBody"]): { data: Site } {
  const { body } = answerOf(new URL("http://localhost/api/public/sites/ana-exemplo"));
  const { data } = body as { data: Site };
  const upTo = look.home.flatMap((part) => (part.block === "highlights" ? [part.up_to] : []))[0] ?? 0;
  return { data: { ...data, accent, look: shownLook(look), highlights: { ...data.highlights, listings: data.highlights.listings.slice(0, upTo) } } };
}
