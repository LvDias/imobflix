import Link from "next/link";
import { X } from "lucide-react";
import type { SiteLinks } from "../links";
import { pricesOf, withFilters, type Filters } from "../list-query";
import { categoryLabels, properties, purposeTexts, reais } from "../text";
import type { ListingPage, Purpose, Site } from "../types";
import { ListFilters } from "./list-filters";
import { AskForContact, NoPropertyYet, TellWhatYouWant } from "./no-property";
import { Cards, PropertyCard } from "./property-card";
import { SiteButtonLink } from "./site-button";
import { wrap } from "./site-frame";

const headings: Record<Purpose, string> = { sale: "Imóveis à venda", rent: "Imóveis para alugar" };
const wishes: Record<Purpose, string> = { sale: "Comprar", rent: "Alugar" };

type ListPageProps = { site: Site; links: SiteLinks; filters: Filters; page: ListingPage };

export function usedFilters(filters: Filters) {
  const { least, most } = pricesOf(filters);
  const used: { label: string; without: Filters }[] = [];
  const add = (label: string | undefined, name: keyof Filters) => {
    if (label) used.push({ label, without: { ...filters, [name]: undefined, page: 1 } });
  };
  add(filters.category && `Tipo: ${categoryLabels[filters.category]}`, "category");
  add(filters.city && `Cidade: ${filters.city}`, "city");
  add(filters.district && `Bairro: ${filters.district}`, "district");
  add(least === undefined ? undefined : `A partir de ${reais(least * 100)}`, "from");
  add(most === undefined ? undefined : `Até ${reais(most * 100)}`, "until");
  add(filters.bedrooms === undefined ? undefined : `Quartos: ${filters.bedrooms} ou mais`, "bedrooms");
  add(filters.parking === undefined ? undefined : `Vagas: ${filters.parking} ou mais`, "parking");
  return used;
}

export function ListPage({ site, links, filters, page: { data, meta, facets, purpose, purposes } }: ListPageProps) {
  const now: Filters = { ...filters, purpose };
  const here = (next: Filters) => withFilters(links.list(), next);
  const inPurpose = purposes.find((item) => item.purpose === purpose)?.count ?? 0;
  const other = purposes.find((item) => item.purpose !== purpose);
  const used = usedFilters(now);
  const { isReversed } = pricesOf(now);
  const clean = links.list(purpose);
  const lastPage = Math.max(1, Math.ceil(meta.total / meta.per_page));

  if (!site.total) {
    return (
      <div className={`${wrap} grid gap-6 pt-7 pb-16`}>
        <h1>Imóveis</h1>
        <NoPropertyYet site={site} links={links} />
      </div>
    );
  }
  return (
    <div className={`${wrap} pt-7 pb-16`}>
      {/* "Comprar" and "Alugar" come first for who listens, and at the right of the title on a wide screen. */}
      <div className="flex flex-wrap items-end justify-between gap-x-8 gap-y-4 lg:flex-row-reverse">
        {purposes.length > 1 && (
          <nav aria-label="Comprar ou alugar">
            <ul className="flex flex-wrap border border-input">
              {(["sale", "rent"] as const).map((item) => (
                <li key={item}>
                  <Link
                    href={here({ ...now, purpose: item, from: undefined, until: undefined, sort: undefined, page: 1 })}
                    prefetch={false}
                    aria-current={item === purpose ? "page" : undefined}
                    className="flex min-h-11 items-center px-4.5 aria-[current=page]:bg-foreground aria-[current=page]:text-background"
                  >
                    {wishes[item]}
                  </Link>
                </li>
              ))}
            </ul>
          </nav>
        )}
        <h1>{headings[purpose]}</h1>
      </div>
      {inPurpose === 0 ? (
        <div className="grid justify-items-start gap-4 pt-8">
          <h2>Nenhum imóvel {purposeTexts[purpose]} agora.</h2>
          {other && (
            <SiteButtonLink href={links.list(other.purpose)}>Ver imóveis {purposeTexts[other.purpose]}</SiteButtonLink>
          )}
          <TellWhatYouWant site={site} />
          <AskForContact site={site} links={links} look={other ? "outline" : "solid"} />
        </div>
      ) : (
        <>
          {!isReversed && <p className="mt-2">{properties(meta.total)}</p>}
          {inPurpose > 1 && (
            <ListFilters action={links.list()} purpose={purpose} filters={now} facets={facets} used={used.length} />
          )}
          {used.length > 0 && (
            <ul className="mt-4 flex flex-wrap items-center gap-2" aria-label="Filtros em uso">
              {used.map(({ label, without }) => (
                <li key={label}>
                  <Link
                    href={here(without)}
                    prefetch={false}
                    className="flex min-h-11 items-center gap-2 border-2 border-(--site-accent) px-3"
                  >
                    <span className="sr-only">Tirar o filtro</span>{" "}
                    {label}
                    <X className="size-4 shrink-0" aria-hidden />
                  </Link>
                </li>
              ))}
              <li>
                <Link href={clean} prefetch={false} className="flex min-h-11 items-center px-3 text-(--site-accent) underline">
                  Limpar filtros
                </Link>
              </li>
            </ul>
          )}
          {isReversed ? (
            <p id="faixa-trocada" role="alert" className="py-8 font-semibold text-destructive">
              O preço inicial é maior que o final. Troque os valores.
            </p>
          ) : data.length ? (
            <div className="pt-6">
              <Cards>
                {data.map((listing, index) => (
                  <PropertyCard key={listing.code} listing={listing} links={links} purpose={purpose} isFirst={index === 0} />
                ))}
              </Cards>
              {lastPage > 1 && (
                <nav aria-label="Páginas" className="mt-12 flex flex-wrap items-center justify-center gap-4">
                  {meta.page > 1 && (
                    <SiteButtonLink href={here({ ...now, page: meta.page - 1 })} look="outline">
                      Anterior
                    </SiteButtonLink>
                  )}
                  <span aria-current="page">
                    Página {meta.page} de {lastPage}
                  </span>
                  {meta.page < lastPage && (
                    <SiteButtonLink href={here({ ...now, page: meta.page + 1 })} look="outline">
                      Próxima
                    </SiteButtonLink>
                  )}
                </nav>
              )}
            </div>
          ) : (
            <div className="grid justify-items-start gap-4 py-8">
              <h2>Nenhum imóvel com estes filtros.</h2>
              <TellWhatYouWant site={site} />
              <div className="flex flex-wrap gap-3">
                <SiteButtonLink href={clean}>Limpar filtros</SiteButtonLink>
                <AskForContact site={site} links={links} look="outline" />
              </div>
            </div>
          )}
        </>
      )}
    </div>
  );
}
