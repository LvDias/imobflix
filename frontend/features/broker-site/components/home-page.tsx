import { Fragment } from "react";
import { whatsappLink, type SiteLinks } from "../links";
import { count, inWords, nameOf } from "../text";
import type { HomeBlock, ListingPage, Purpose, Site } from "../types";
import { HomeSearch } from "./home-search";
import { Creci, Face } from "./identity";
import { LookPicture } from "./look-picture";
import { AskForContact, NoPropertyYet } from "./no-property";
import { Cards, PropertyCard } from "./property-card";
import { SiteButtonLink, WhatsappButton } from "./site-button";
import { wrap } from "./site-frame";

const seeAll: Record<Purpose, [string, string]> = {
  sale: ["imóvel à venda", "imóveis à venda"],
  rent: ["imóvel para alugar", "imóveis para alugar"],
};

export const showsSearch = (site: Site) => site.look.home.some(({ block }) => block === "search");

type HomePageProps = { site: Site; links: SiteLinks; facets: ListingPage["facets"][] };
type PartProps = { site: Site; links: SiteLinks };

function Opening({ site, links }: PartProps) {
  const name = nameOf(site);
  const { size, picture } = site.look.opening;
  const isLarge = size === "large";
  const words = (
    <div className="grid min-w-0 content-center justify-items-start gap-3">
      <h1 className={isLarge ? "text-[min(15vw,clamp(2.75rem,1.6rem+5.4vw,5.5rem))]! leading-[0.98]!" : undefined}>{name}</h1>
      <Creci site={site} className="text-[1.0625rem]" />
      {site.headline && <p className="max-w-120 text-[clamp(1.125rem,1rem+0.6vw,1.375rem)] leading-normal">{site.headline}</p>}
      <div className={`flex flex-wrap gap-3 ${isLarge ? "mt-3" : "mt-1"}`}>
        {site.total > 0 && <SiteButtonLink href={links.list()}>Ver imóveis</SiteButtonLink>}
        <SiteButtonLink href={links.contact} look="outline">
          Falar com {name}
        </SiteButtonLink>
      </div>
    </div>
  );
  if (isLarge) {
    return (
      <section className={`${wrap} grid gap-6 pt-3 pb-12 lg:items-center lg:gap-12 lg:pt-8 ${picture ? "lg:grid-cols-2" : ""}`}>
        {words}
        {picture && (
          <LookPicture
            {...{ picture, name, links }}
            sizes="(min-width: 1024px) 50vw, 100vw"
            isFirst
            photoClassName="site-steps aspect-5/4"
          />
        )}
      </section>
    );
  }
  return (
    <section className={`${wrap} flex flex-wrap items-center gap-x-10 gap-y-5 pt-5 pb-10 lg:pt-8`}>
      {picture && (
        <LookPicture
          {...{ picture, name, links }}
          sizes="(min-width: 640px) 240px, 160px"
          isFirst
          className="w-40 sm:w-60"
          photoClassName="aspect-square"
        />
      )}
      <div className="min-w-0 flex-[1_1_18rem]">{words}</div>
    </section>
  );
}

function Highlights({ site, links, size }: PartProps & { size: Extract<HomeBlock, { block: "highlights" }>["size"] }) {
  const { are_chosen: areChosen, listings } = site.highlights;
  const sizeOf = (index: number) => {
    if (size === "list") return "row";
    return size === "first_large" && index === 0 ? "large" : "usual";
  };
  return (
    <section className={`${wrap} grid gap-7 py-14`}>
      {listings.length ? (
        <>
          <h2>{areChosen ? "Imóveis em destaque" : "Imóveis"}</h2>
          <Cards inList={size === "list"}>
            {listings.map((listing, index) => (
              <PropertyCard key={listing.code} listing={listing} links={links} size={sizeOf(index)} />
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
  );
}

function About({ site, links }: PartProps) {
  const name = nameOf(site);
  return (
    <section className={`${wrap} grid gap-6 pt-4 pb-10 lg:grid-cols-[22rem_1fr] lg:gap-12`}>
      <h2>Sobre {name}</h2>
      <div className="grid max-w-prose min-w-0 justify-items-start gap-5">
        <p className="line-clamp-8 text-[1.0625rem] whitespace-pre-line">{site.presentation}</p>
        <SiteButtonLink href={links.about} look="outline">
          Mais sobre {name}
        </SiteButtonLink>
      </div>
    </section>
  );
}

function Areas({ site }: { site: Site }) {
  return (
    <section className={`${wrap} grid gap-6 pt-4 pb-16 lg:grid-cols-[22rem_1fr] lg:gap-12`}>
      <div>
        <h2>Onde {nameOf(site)} atende</h2>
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
  );
}

function Contact({ site, links }: PartProps) {
  const name = nameOf(site);
  return (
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
  );
}

// `facets`: what can be searched, of each purpose that the site has. The API already left out the parts without anything
// to show.
export function HomePage({ site, links, facets }: HomePageProps) {
  const part = (block: HomeBlock) => {
    switch (block.block) {
      case "search":
        return (
          facets.length > 0 && (
            <HomeSearch links={links} purposes={site.purposes.map(({ purpose }) => purpose)} facets={facets} />
          )
        );
      case "highlights":
        return <Highlights site={site} links={links} size={block.size} />;
      case "about":
        return <About site={site} links={links} />;
      case "areas":
        return <Areas site={site} />;
      case "contact":
        return <Contact site={site} links={links} />;
    }
  };
  return (
    <>
      <Opening site={site} links={links} />
      {site.look.home.map((block) => (
        <Fragment key={block.block}>{part(block)}</Fragment>
      ))}
    </>
  );
}
