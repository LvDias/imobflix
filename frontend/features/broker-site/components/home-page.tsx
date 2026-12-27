import { whatsappLink, type SiteLinks } from "../links";
import { count, inWords, nameOf } from "../text";
import type { ListingPage, Purpose, Site } from "../types";
import { HomeSearch } from "./home-search";
import { Creci, Face } from "./identity";
import { AskForContact, NoPropertyYet } from "./no-property";
import { Cards, PropertyCard } from "./property-card";
import { SiteButtonLink, WhatsappButton } from "./site-button";
import { wrap } from "./site-frame";
import { SitePhoto } from "./site-photo";

const seeAll: Record<Purpose, [string, string]> = {
  sale: ["imóvel à venda", "imóveis à venda"],
  rent: ["imóvel para alugar", "imóveis para alugar"],
};

export const showsSearch = (site: Site) => site.total >= 4 && site.purposes.length > 0;

type HomePageProps = { site: Site; links: SiteLinks; facets: ListingPage["facets"][] };

// `facets`: what can be searched, of each purpose that the site has.
export function HomePage({ site, links, facets }: HomePageProps) {
  const name = nameOf(site);
  const { are_chosen: areChosen, listings } = site.highlights;
  return (
    <>
      <section className={`${wrap} grid gap-6 pt-3 pb-12 lg:grid-cols-2 lg:items-center lg:gap-12 lg:pt-8`}>
        <div className="grid min-w-0 justify-items-start gap-3">
          <h1 className="text-[min(15vw,clamp(2.75rem,1.6rem+5.4vw,5.5rem))]! leading-[0.98]!">{name}</h1>
          <Creci site={site} className="text-[1.0625rem]" />
          {site.headline && <p className="max-w-120 text-[clamp(1.125rem,1rem+0.6vw,1.375rem)] leading-normal">{site.headline}</p>}
          <div className="mt-3 flex flex-wrap gap-3">
            {site.total > 0 && <SiteButtonLink href={links.list()}>Ver imóveis</SiteButtonLink>}
            <SiteButtonLink href={links.contact} look="outline">
              Falar com {name}
            </SiteButtonLink>
          </div>
        </div>
        {site.portrait.length > 0 && (
          <SitePhoto
            images={site.portrait}
            alt={`Foto de ${name}`}
            sizes="(min-width: 1024px) 50vw, 100vw"
            isFirst
            className="site-steps aspect-5/4 w-full"
          />
        )}
      </section>
      {showsSearch(site) && facets.length > 0 && (
        <HomeSearch links={links} purposes={site.purposes.map(({ purpose }) => purpose)} facets={facets} />
      )}
      <section className={`${wrap} grid gap-7 py-14`}>
        {listings.length ? (
          <>
            <h2>{areChosen ? "Imóveis em destaque" : "Imóveis"}</h2>
            <Cards>
              {listings.map((listing) => (
                <PropertyCard key={listing.code} listing={listing} links={links} />
              ))}
            </Cards>
            {site.total > listings.length && (
              <div className="flex flex-wrap gap-3">
                {site.purposes.map(({ purpose, count: total }) => (
                  <SiteButtonLink key={purpose} href={links.list(purpose)} look="outline">
                    Ver {count(total, ...seeAll[purpose])}
                  </SiteButtonLink>
                ))}
              </div>
            )}
          </>
        ) : (
          <NoPropertyYet site={site} links={links} />
        )}
      </section>
      {site.cities.length + site.neighborhoods.length > 0 && (
        <section className={`${wrap} grid gap-6 pt-4 pb-16 lg:grid-cols-[22rem_1fr] lg:gap-12`}>
          <div>
            <h2>Onde {name} atende</h2>
            {site.cities.length > 0 && <p className="mt-3 max-w-96">{inWords(site.cities)}</p>}
          </div>
          {site.neighborhoods.length > 0 && (
            <ul className="flex flex-wrap gap-x-8 gap-y-1">
              {site.neighborhoods.slice(0, 12).map((neighborhood) => (
                <li key={neighborhood} className="site-display min-h-11 min-w-0 text-[clamp(1.5rem,1.1rem+1.9vw,2.5rem)]">
                  {neighborhood}
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
      <section className="bg-muted">
        <div className={`${wrap} flex flex-wrap items-center gap-x-8 gap-y-5 py-10`}>
          <Face site={site} isLarge />
          <div className="min-w-0 flex-[1_1_16rem]">
            <h2>Fale com {name}</h2>
            <Creci site={site} />
            <p>Conte o que você procura.</p>
          </div>
          <div className="flex flex-wrap gap-3">
            <AskForContact site={site} links={links} />
            {/* Without the form, the button above is already the conversation. */}
            {site.form && site.whatsapp && <WhatsappButton href={whatsappLink(site.whatsapp)} />}
          </div>
        </div>
      </section>
    </>
  );
}
