import type { Metadata } from "next";
import { readListings, readSite } from "@/features/broker-site/api/read-site";
import { HomePage, showsSearch } from "@/features/broker-site/components/home-page";
import { siteLinks } from "@/features/broker-site/links";
import { homeMetadata, siteMetadata } from "@/features/broker-site/metadata";
import { siteBase } from "@/lib/broker-site/base";

type Props = { params: Promise<{ address: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  return siteMetadata(await readSite((await params).address), homeMetadata);
}

export default async function SiteHome({ params }: Props) {
  // The layout says what is wrong.
  const { data: site } = await readSite((await params).address);
  if (!site) return null;
  const lists = showsSearch(site)
    ? await Promise.all(site.purposes.map(({ purpose }) => readListings(site.address, { purpose })))
    : [];
  // Without the options, there is no search: the rest of the page goes on.
  const facets = lists.every((list) => list.data) ? lists.flatMap((list) => list.data?.facets ?? []) : [];
  return <HomePage site={site} links={siteLinks(siteBase(site.address))} facets={facets} />;
}
