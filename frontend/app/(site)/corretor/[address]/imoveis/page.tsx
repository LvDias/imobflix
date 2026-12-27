import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { readListings, readSite } from "@/features/broker-site/api/read-site";
import { ListPage } from "@/features/broker-site/components/list-page";
import { SiteProblem } from "@/features/broker-site/components/site-problem";
import { siteLinks } from "@/features/broker-site/links";
import { onlyKnown, readFilters, toApiQuery } from "@/features/broker-site/list-query";
import { listMetadata, siteMetadata } from "@/features/broker-site/metadata";
import { siteBase } from "@/lib/broker-site/base";

type Props = {
  params: Promise<{ address: string }>;
  searchParams: Promise<Record<string, string | string[] | undefined>>;
};

async function read({ params, searchParams }: Props) {
  const { address } = await params;
  const asked = readFilters(await searchParams);
  const page = await readListings(address, toApiQuery(asked));
  if (!page.data) return { page, filters: asked };
  const filters = onlyKnown(asked, page.data.facets);
  const isSame = JSON.stringify(toApiQuery(filters)) === JSON.stringify(toApiQuery(asked));
  return { filters, page: isSame ? page : await readListings(address, toApiQuery(filters)) };
}

export async function generateMetadata(props: Props): Promise<Metadata> {
  const site = await readSite((await props.params).address);
  const { page, filters } = await read(props);
  return siteMetadata(site, (found, links) => listMetadata(found, links, filters, page.data));
}

export default async function SiteList(props: Props) {
  const { data: site } = await readSite((await props.params).address);
  if (!site) return null;
  const { page, filters } = await read(props);
  if (!page.data) return <SiteProblem problem={page.problem} />;
  const { meta } = page.data;
  if (meta.total > 0 && filters.page > Math.ceil(meta.total / meta.per_page)) notFound();
  return <ListPage site={site} links={siteLinks(siteBase(site.address))} filters={filters} page={page.data} />;
}
