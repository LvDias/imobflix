import Link from "next/link";
import { ArrowLeft, BedDouble, Bath, Car, Check, MapPin, Ruler, ShowerHead } from "lucide-react";
import { businessDate, formatDay } from "@/components/shared/business-date";
import type { SiteLinks } from "../links";
import { whatsappLink } from "../links";
import { detailsOf, freeFrom, guaranteesText, mainNumbers, nameOf, reais } from "../text";
import type { Listing, Site } from "../types";
import { Amount, barRoom } from "./amount";
import { ContactForm } from "./contact-form";
import { Gallery } from "./gallery";
import { Face, Identity } from "./identity";
import { PhoneBar } from "./phone-bar";
import { Cards, PropertyCard, ReservedBadge } from "./property-card";
import { buttonClass, linkClass } from "./site-button";
import { wrap } from "./site-frame";

const askId = "pedir-contato";

const numberIcons = { area: Ruler, bedrooms: BedDouble, suites: Bath, bathrooms: ShowerHead, parking: Car };

function Accepted({ children }: { children: React.ReactNode }) {
  return (
    <li className="flex items-center gap-2">
      <Check className="size-5 shrink-0 text-(--site-accent)" aria-hidden />
      {children}
    </li>
  );
}

function Rows({ rows }: { rows: [string, string][] }) {
  return (
    <dl className="w-full">
      {rows.map(([name, value]) => (
        <div key={name} className="flex flex-wrap justify-between gap-x-4 border-b py-2">
          <dt className="text-muted-foreground">{name}</dt>
          <dd className="font-semibold">{value}</dd>
        </div>
      ))}
    </dl>
  );
}

function Prices({ site, listing }: { site: Site; listing: Listing }) {
  const { sale, rent, condominium_fee_cents: fee, property_tax: tax } = listing;
  const costs: [string, string][] = [
    ...(typeof fee === "number" ? [["Condomínio", `${reais(fee)} por mês`] as [string, string]] : []),
    ...(tax ? [["IPTU", `${reais(tax.amount_cents)} por ${tax.period === "monthly" ? "mês" : "ano"}`] as [string, string]] : []),
  ];
  return (
    <div className="grid min-w-0 content-start gap-5 lg:col-start-2 lg:row-start-1 lg:row-end-3">
      {listing.is_reserved && <ReservedBadge className="justify-self-start" />}
      {sale && (
        <div className="grid min-w-0 gap-2">
          <p>
            <span className="sr-only">Preço de venda: </span>
            <span aria-hidden className="block font-semibold">
              À venda
            </span>
            <Amount cents={sale.price_cents} size="page" />
          </p>
          {(sale.accepts_financing || sale.accepts_exchange) && (
            <ul>
              {sale.accepts_financing && <Accepted>Aceita financiamento</Accepted>}
              {sale.accepts_exchange && <Accepted>Aceita permuta</Accepted>}
            </ul>
          )}
        </div>
      )}
      {rent && (
        <div className="grid min-w-0 gap-2">
          <p>
            <span className="sr-only">Aluguel: </span>
            <span aria-hidden className="block font-semibold">
              Para alugar
            </span>
            <Amount cents={rent.rent_cents} size="page" />
            <span className="inline-block"> por mês</span>
          </p>
          {rent.available_from && <p>{freeFrom(rent.available_from, businessDate())}</p>}
          {rent.guarantees.length > 0 && (
            <p>
              {guaranteesText(rent.guarantees)}.
              {rent.guarantees.length > 1 && ` Você escolhe uma delas com ${nameOf(site)}.`}
            </p>
          )}
        </div>
      )}
      {costs.length > 0 && <Rows rows={costs} />}
      {listing.is_reserved && (
        <p>Este imóvel está reservado. Peça contato se quiser saber se ele voltar a ficar disponível.</p>
      )}
    </div>
  );
}

export type SendTo = { address: string } | "preview";

type PropertyPageProps = { site: Site; links: SiteLinks; listing: Listing; sendTo: SendTo };

export function PropertyPage({ site, links, listing, sendTo }: PropertyPageProps) {
  const { sale, rent } = listing;
  const place = `${listing.district}, ${listing.city} · ${listing.state}`;
  const numbers = mainNumbers(listing);
  const shownNumbers = (Object.keys(numberIcons) as (keyof typeof numberIcons)[]).filter((name) => numbers[name]);
  const isOnlyToRent = !sale;
  const publishedOn = formatDay(businessDateOf(listing.published_at));
  // Two prices, or a long one, take the line, and the button goes under them. "por mês" is in the 4rem.
  const roomInBar = sale && rent ? "15rem" : sale ? barRoom(sale.price_cents) : rent ? `calc(${barRoom(rent.rent_cents)} + 4rem)` : undefined;
  return (
    <>
      <article className={`${wrap} pt-2 pb-16`}>
        <p>
          <Link href={links.list()} prefetch={false} className={`inline-flex min-h-11 items-center gap-1.5 ${linkClass}`}>
            <ArrowLeft className="size-5" aria-hidden />
            Imóveis
          </Link>
        </p>
        <Gallery photos={listing.photos} title={listing.title} />
        <div className="grid gap-7 pt-6 lg:grid-cols-[minmax(0,1fr)_22rem] lg:grid-rows-[auto_auto_1fr] lg:gap-x-16">
          <header className="min-w-0">
            <h1 className="text-[min(13vw,clamp(1.875rem,1.4rem+2.1vw,3rem))]!">{listing.title}</h1>
            <p className="mt-2 text-[1.0625rem]">{place}</p>
            <p className="text-muted-foreground">Código {listing.code}</p>
          </header>
          <Prices site={site} listing={listing} />
          <div className="grid min-w-0 content-start gap-9 lg:row-start-2 lg:row-end-4 [&_h2]:text-[min(12vw,1.625rem)]! [&_section]:grid [&_section]:max-w-prose [&_section]:gap-3">
            {shownNumbers.length > 0 && (
              <ul className="flex flex-wrap gap-x-8 gap-y-4 border-y py-5">
                {shownNumbers.map((name) => {
                  const Icon = numberIcons[name];
                  return (
                    <li key={name} className="flex items-center gap-2">
                      <Icon className="size-5 shrink-0" aria-hidden />
                      {numbers[name]}
                    </li>
                  );
                })}
              </ul>
            )}
            {listing.description && (
              <section>
                <h2>Sobre o imóvel</h2>
                <p className="whitespace-pre-line">{listing.description}</p>
              </section>
            )}
            <section>
              <h2>Características</h2>
              <Rows rows={detailsOf(listing)} />
            </section>
            <section>
              <h2>Localização</h2>
              <p className="flex gap-2 font-semibold">
                <MapPin className="size-5 shrink-0" aria-hidden />
                {place}
              </p>
              <p>O endereço completo é informado por {nameOf(site)} no atendimento.</p>
            </section>
          </div>
          <section
            id={askId}
            tabIndex={-1}
            aria-labelledby={`${askId}-titulo`}
            className="grid min-w-0 scroll-mt-4 content-start gap-5 self-start bg-muted p-5 outline-none lg:col-start-2 lg:row-start-3 lg:[@media(min-height:56rem)]:sticky lg:[@media(min-height:56rem)]:top-4 [&_h2]:text-[min(12vw,1.625rem)]!"
          >
            <h2 id={`${askId}-titulo`}>Gostou deste imóvel?</h2>
            <div className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1">
              <Face site={site} />
              <Identity site={site} />
            </div>
            <ContactForm
              name={nameOf(site)}
              form={site.form ?? undefined}
              whatsapp={site.whatsapp ? whatsappLink(site.whatsapp, { code: listing.code, isOnlyToRent }) : undefined}
              generalWhatsapp={site.whatsapp ? whatsappLink(site.whatsapp) : undefined}
              list={links.list()}
              sendTo={sendTo}
              listing={{
                code: listing.code,
                title: listing.title,
                isReserved: listing.is_reserved,
                purposes: [...(sale ? (["sale"] as const) : []), ...(rent ? (["rent"] as const) : [])],
              }}
            />
          </section>
        </div>
        {listing.similar.length > 0 && (
          <section className="mt-14 grid gap-6 [&_h2]:text-[min(12vw,1.625rem)]!">
            <h2>Outros imóveis no {listing.district}</h2>
            <Cards>
              {listing.similar.map((similar) => (
                <PropertyCard key={similar.code} listing={similar} links={links} />
              ))}
            </Cards>
          </section>
        )}
        <p className="mt-10 text-sm text-muted-foreground">Publicado em {publishedOn}.</p>
      </article>
      <PhoneBar formId={askId}>
        <div className="grid shrink grow-[99] gap-0.5" style={{ flexBasis: roomInBar }}>
          {sale && <Amount cents={sale.price_cents} size="bar" />}
          {rent && (
            <p className="flex flex-wrap items-baseline gap-x-1.5">
              <Amount cents={rent.rent_cents} size="bar" className="w-auto flex-[0_1_calc(var(--wide)*var(--usual))]" />
              <span className="text-sm">por mês</span>
            </p>
          )}
        </div>
        <a href={`#${askId}`} className={buttonClass("solid", "grow")}>
          Pedir contato
        </a>
      </PhoneBar>
    </>
  );
}

const saoPauloDay = new Intl.DateTimeFormat("sv-SE", { timeZone: "America/Sao_Paulo" });
const businessDateOf = (moment: string) => saoPauloDay.format(new Date(moment));

export function PropertyGone({ site, links }: { site: Site; links: SiteLinks }) {
  const cards = site.highlights.listings.slice(0, 3);
  return (
    <div className={`${wrap} grid gap-10 pt-9 pb-16`}>
      <div className="grid max-w-prose justify-items-start gap-4">
        <h1>Este imóvel não está neste site.</h1>
        <p>Ele pode ter sido vendido, alugado ou retirado. Veja outros imóveis de {nameOf(site)}.</p>
        <Link href={links.list()} prefetch={false} className={buttonClass("solid")}>
          Ver imóveis
        </Link>
      </div>
      {cards.length > 0 && (
        <Cards>
          {cards.map((listing) => (
            <PropertyCard key={listing.code} listing={listing} links={links} />
          ))}
        </Cards>
      )}
    </div>
  );
}
