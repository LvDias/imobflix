"use client";

import { useQueries, useQuery, type UseQueryResult } from "@tanstack/react-query";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { retryAdvice } from "@/components/shared/failure-text";
import { Skeleton } from "@/components/ui/skeleton";
import { AboutPage } from "../components/about-page";
import { ContactPage } from "../components/contact-page";
import { HomePage, showsSearch } from "../components/home-page";
import { ListPage } from "../components/list-page";
import { NoSuchPage } from "../components/no-such-page";
import { PropertyGone, PropertyPage } from "../components/property-page";
import { SiteFrame } from "../components/site-frame";
import { useSitePathname, useSiteSearch } from "../components/site-place";
import { SiteProblem } from "../components/site-problem";
import { codeOf, siteLinks, type SiteLinks } from "../links";
import { onlyKnown, readFilters, toApiQuery } from "../list-query";
import type { Draft } from "../templates/api";
import type { Site } from "../types";
import { readPreviewAddress } from "./address";
import { draftQuery, previewListingQuery, previewListingsQuery, previewQuery } from "./api";

type PageProps = { site: Site; links: SiteLinks };

function Loading() {
  return (
    <Delayed>
      <div aria-busy="true" className="mx-auto grid max-w-5xl gap-6 p-6">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-12 w-2/3" />
        <Skeleton className="h-64 w-full" />
      </div>
    </Delayed>
  );
}

// What has no data yet: it loads, or it failed.
function Waiting({ readings }: { readings: UseQueryResult<unknown>[] }) {
  const failed = readings.filter(({ isError, data }) => isError && data === undefined);
  if (!failed.length) return <Loading />;
  return (
    <ErrorState
      description={retryAdvice(failed[0].error)}
      retrying={failed.some(({ isFetching }) => isFetching)}
      onRetry={() => failed.forEach(({ refetch }) => void refetch())}
    />
  );
}

function Home({ site, links }: PageProps) {
  const lists = useQueries({
    queries: showsSearch(site) ? site.purposes.map(({ purpose }) => previewListingsQuery({ purpose })) : [],
  });
  if (lists.some(({ data }) => !data)) return <Waiting readings={lists} />;
  return <HomePage site={site} links={links} facets={lists.flatMap(({ data }) => data?.facets ?? [])} />;
}

function List({ site, links }: PageProps) {
  const asked = readFilters(Object.fromEntries(useSiteSearch()));
  const first = useQuery(previewListingsQuery(toApiQuery(asked)));
  // A filter that this site does not have is ignored: then it is another reading.
  const filters = first.data ? onlyKnown(asked, first.data.facets) : asked;
  const reading = useQuery({ ...previewListingsQuery(toApiQuery(filters)), enabled: Boolean(first.data) });
  const page = reading.data;
  if (!page) return <Waiting readings={[first, reading]} />;
  if (page.meta.total > 0 && filters.page > Math.ceil(page.meta.total / page.meta.per_page)) return <NoSuchPage />;
  // The fields of the filters are the browser's, and keep what they had: another address needs new ones.
  return <ListPage key={JSON.stringify(filters)} site={site} links={links} filters={filters} page={page} />;
}

function Property({ site, links, slug }: PageProps & { slug: string }) {
  const reading = useQuery(previewListingQuery(codeOf(slug)));
  if (reading.data === undefined) return <Waiting readings={[reading]} />;
  if (!reading.data) return <PropertyGone site={site} links={links} />;
  return <PropertyPage key={slug} site={site} links={links} listing={reading.data} sendTo="preview" />;
}

function Page({ path, ...props }: PageProps & { path: string }) {
  if (!path) return <Home {...props} />;
  if (path === "/imoveis") return <List {...props} />;
  if (path === "/sobre") return <AboutPage {...props} />;
  if (path === "/contato") return <ContactPage {...props} sendTo="preview" />;
  const [, slug] = /^\/imoveis\/([^/]+)$/.exec(path) ?? [];
  return slug ? <Property {...props} slug={slug} /> : <SiteProblem problem="missing" />;
}

function Pages({ reading, base, path }: { reading: UseQueryResult<Site>; base: string; path: string }) {
  const site = reading.data;
  if (!site) return <Waiting readings={[reading]} />;
  const links = siteLinks(base);
  return (
    <SiteFrame site={site} links={links}>
      <Page site={site} links={links} path={path} />
    </SiteFrame>
  );
}

// The pages of the public, with the own data, also while the site is off.
export function PreviewPage() {
  const { choice, ...place } = readPreviewAddress(useSitePathname());
  const reading = useQuery(previewQuery(choice));
  return <Pages reading={reading} {...place} />;
}

export function DraftPages({ draft, base }: { draft: Draft; base: string }) {
  const pathname = useSitePathname();
  const reading = useQuery(draftQuery(draft));
  return <Pages reading={reading} base={base} path={pathname.slice(base.length)} />;
}
