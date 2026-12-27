import type { Metadata } from "next";
import type { Problem } from "./api/read-site";
import { siteBase } from "@/lib/broker-site/base";
import { siteLinks, type SiteLinks } from "./links";
import { withFilters, type Filters } from "./list-query";
import { creciOf, inWords, mainNumbers, nameOf, properties, purposeTexts, reais } from "./text";
import type { Listing, ListingPage, Photo, Site } from "./types";
import { problemTitle } from "./components/site-problem";
import { usedFilters } from "./components/list-page";

type PublicSite = Site & { address: string };
type Reading<Data> = { data?: Data; problem?: Problem };
type Page = { title: string; description?: string; canonical?: string; photo?: Photo["images"][number]; isLeftOut?: boolean };

// Out of the search engines when it has a problem: it is not what the page is.
const problemPage = (problem: Problem): Page => ({ title: problemTitle(problem), isLeftOut: true });

export function siteMetadata(
  { data: site, problem }: Reading<PublicSite>,
  describe: (site: PublicSite, links: SiteLinks) => Page,
): Metadata {
  const { title, description, canonical, photo, isLeftOut } = site
    ? describe(site, siteLinks(siteBase(site.address)))
    : problemPage(problem ?? "down");
  const picture = photo ?? site?.portrait.at(-1);
  return {
    // Without the name of the product after it.
    title: { absolute: title },
    description,
    alternates: canonical ? { canonical } : undefined,
    robots: isLeftOut ? { index: false, follow: true } : undefined,
    openGraph: {
      title,
      description,
      siteName: site ? nameOf(site) : undefined,
      locale: "pt_BR",
      type: "website",
      url: canonical,
      images: picture ? [{ url: picture.url, width: picture.width, height: picture.height }] : [],
    },
  };
}

const inCity = (site: Site) => (site.cities.length ? ` em ${site.cities[0]}` : "");

const summary = (text: string, most = 200) => (text.length > most ? `${text.slice(0, most - 1).trimEnd()}…` : text);

export function homeMetadata(site: PublicSite, links: SiteLinks): Page {
  const has = inWords(site.purposes.map(({ purpose }) => purposeTexts[purpose]));
  const cities = site.cities.length ? ` em ${inWords(site.cities)}` : "";
  return {
    title: `${nameOf(site)}, ${creciOf(site).title ? "corretor(a) de imóveis" : "imóveis"}${inCity(site)}`,
    description: site.headline ?? `Imóveis ${has}${cities}. ${creciOf(site).number}.`.replace("Imóveis  ", "Imóveis "),
    canonical: links.home,
  };
}

export function aboutMetadata(site: PublicSite, links: SiteLinks): Page {
  const [firstLine] = site.presentation?.trim().split("\n") ?? [];
  return {
    title: `Sobre ${nameOf(site)}`,
    description: summary(firstLine || `${nameOf(site)} atende${inCity(site)}. ${creciOf(site).number}.`),
    canonical: links.about,
  };
}

export const contactMetadata = (site: PublicSite, links: SiteLinks): Page => ({
  title: `Falar com ${nameOf(site)}`,
  description: site.headline ?? `Conte o que você procura. ${creciOf(site).number}.`,
  canonical: links.contact,
});

export function listMetadata(site: PublicSite, links: SiteLinks, filters: Filters, page?: ListingPage): Page {
  if (!page) return { title: `Imóveis · ${nameOf(site)}`, isLeftOut: true };
  const kind = purposeTexts[page.purpose];
  const { total } = page.meta;
  const isFiltered =
    usedFilters(filters).length > 0 || [filters.sort, filters.from, filters.until].some((value) => value !== undefined);
  return {
    title: isFiltered ? `${properties(total)} ${kind} · ${nameOf(site)}` : `Imóveis ${kind}${inCity(site)} · ${nameOf(site)}`,
    description: `${properties(total)} ${kind} com ${nameOf(site)}, ${creciOf(site).number}.`,
    canonical: isFiltered ? undefined : withFilters(links.list(), { purpose: page.purpose, page: filters.page }),
    isLeftOut: isFiltered || total === 0,
  };
}

export function listingMetadata(site: PublicSite, links: SiteLinks, listing?: Reading<Listing>): Page {
  if (listing?.problem) return problemPage(listing.problem);
  if (!listing?.data) return { title: `Este imóvel não está neste site · ${nameOf(site)}`, isLeftOut: true };
  const { title, code, slug, sale, rent, photos } = listing.data;
  const { area, bedrooms, parking } = mainNumbers(listing.data);
  const numbers = [area, bedrooms, parking].filter(Boolean).join(", ");
  return {
    title: `${title} · ${nameOf(site)}`,
    description: [
      numbers && `${numbers}.`,
      sale && `À venda por ${reais(sale.price_cents)}.`,
      rent && `Aluguel de ${reais(rent.rent_cents)} por mês.`,
      `Código ${code}.`,
    ]
      .filter(Boolean)
      .join(" "),
    canonical: links.listing(slug),
    photo: photos[0].images.at(-1),
  };
}
