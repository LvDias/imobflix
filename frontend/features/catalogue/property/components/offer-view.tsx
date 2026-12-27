import { useId } from "react";
import { formatDay } from "@/components/shared/business-date";
import { propertyStatuses } from "@/components/shared/property-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { Value, Values } from "@/components/shared/values";
import { areaText, categoryLabels, cityText, creciText, fullPrice, type Category } from "../../shared/text";
import type { Offer } from "../api/use-offer";
import { OfferPhotos } from "./offer-photos";

const inWords = new Intl.ListFormat("pt-BR", { type: "conjunction" });
const withPrivateArea: Category[] = [
  "apartment",
  "studio",
  "flat",
  "loft",
  "penthouse",
  "office",
  "store",
  "floor_slab",
  "commercial_point",
];

function detailsOf(offer: Offer) {
  const isPart = withPrivateArea.includes(offer.category);
  const area = (value: string | null | undefined) => value && areaText(value, offer.area_unit);
  const choice = (value: boolean | null | undefined) => (typeof value === "boolean" ? (value ? "Sim" : "Não") : undefined);
  const details: [string, string | number | null | undefined][] = [
    [isPart ? "Área privativa" : "Área construída", area(offer.private_area)],
    [isPart ? "Área total" : "Área do terreno", area(offer.total_area)],
    ["Quartos", offer.bedrooms],
    ["Suítes", offer.suites],
    ["Banheiros", offer.bathrooms],
    ["Vagas", offer.parking_spaces],
    ["Salas", offer.rooms],
    ["Andares", offer.floors],
    ["Ano de construção", offer.built_in],
    ["Banheiro privativo", choice(offer.private_bathroom)],
    ["Mobiliado", choice(offer.furnished)],
  ];
  return details.filter(([, value]) => value !== null && value !== undefined && value !== "");
}

function chargesOf({ condominium_fee_cents: condominium, property_tax: tax }: Offer) {
  return [
    typeof condominium === "number" && `Condomínio ${fullPrice(condominium)} por mês`,
    tax && `IPTU ${fullPrice(tax.amount_cents)} por ${tax.period === "monthly" ? "mês" : "ano"}`,
  ]
    .filter(Boolean)
    .join(" · ");
}

function Part({ title, children }: { title: string; children: React.ReactNode }) {
  const id = useId();
  return (
    <section aria-labelledby={id} className="space-y-3">
      <h2 id={id} className="font-semibold">
        {title}
      </h2>
      {children}
    </section>
  );
}

// All that another broker sees of a property, and nothing that asks the API for more: who offers it reads the same before
// offering. `children`: what comes under "Quem captou".
export function OfferView({ offer, children }: { offer: Offer; children?: React.ReactNode }) {
  const details = detailsOf(offer);
  const charges = chargesOf(offer);
  const { captor } = offer;
  const accepts = [offer.accepts_financing && "Aceita financiamento", offer.accepts_exchange && "Aceita permuta"].filter(Boolean);
  const cities = offer.captor_cities.map(({ name }) => name);
  return (
    <div className="space-y-6">
      <div className="space-y-2">
        {offer.is_reserved && <StatusBadge status={propertyStatuses.reserved} />}
        <p className="text-sm text-muted-foreground wrap-anywhere">
          {categoryLabels[offer.category]} · {offer.district}, {cityText({ name: offer.city, state: offer.state })}
        </p>
      </div>
      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_20rem] lg:items-start">
        <div className="min-w-0 space-y-6">
          <OfferPhotos photos={offer.photos} />
          <div className="space-y-1 text-sm">
            <p className="text-xl font-semibold tabular-nums">{fullPrice(offer.price_cents)}</p>
            {accepts.length > 0 && <p>{accepts.join(" · ")}</p>}
            {charges && <p className="tabular-nums">{charges}</p>}
          </div>
          {details.length > 0 && (
            <Part title="Características">
              <Values>
                {details.map(([label, value]) => (
                  <Value key={label} label={label}>
                    {String(value)}
                  </Value>
                ))}
              </Values>
            </Part>
          )}
          {offer.description && (
            <Part title="Descrição">
              <p className="text-sm whitespace-pre-wrap wrap-anywhere">{offer.description}</p>
            </Part>
          )}
        </div>
        <div className="min-w-0 space-y-6">
          <Part title="Quem captou">
            <div className="space-y-1 text-sm wrap-anywhere">
              <p>{captor.professional_name}</p>
              <p>{creciText(captor.creci)}</p>
              {cities.length > 0 && <p>Atende em {inWords.format(cities)}.</p>}
            </div>
          </Part>
          {children}
        </div>
      </div>
      <OfferNotes offer={offer} />
    </div>
  );
}

function OfferNotes({ offer: { captor, code, offered_on } }: { offer: Offer }) {
  const email = process.env.NEXT_PUBLIC_SUPPORT_EMAIL;
  const subject = encodeURIComponent(`Problema no imóvel ${code} do catálogo`);
  const body = encodeURIComponent(`Imóvel: ${code}\nQuem captou: ${captor.professional_name}\n\n`);
  return (
    <div className="space-y-1 border-t pt-4 text-sm text-muted-foreground wrap-anywhere">
      <p>No catálogo desde {formatDay(offered_on)}.</p>
      <p>Antes de oferecer a um cliente, combine com {captor.professional_name}.</p>
      {email && (
        <a
          href={`mailto:${email}?subject=${subject}&body=${body}`}
          className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
        >
          Avisar sobre um problema
        </a>
      )}
    </div>
  );
}
