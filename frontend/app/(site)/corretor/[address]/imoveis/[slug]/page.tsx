import type { Metadata } from "next";
import { readListing, readSite } from "@/features/broker-site/api/read-site";
import { PropertyGone, PropertyPage } from "@/features/broker-site/components/property-page";
import { SiteProblem } from "@/features/broker-site/components/site-problem";
import { siteLinks } from "@/features/broker-site/links";
import { listingMetadata, siteMetadata } from "@/features/broker-site/metadata";
import { siteBase } from "@/lib/broker-site/base";

type Props = { params: Promise<{ address: string; slug: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { address, slug } = await params;
  const [site, listing] = await Promise.all([readSite(address), readListing(address, slug)]);
  return siteMetadata(site, (found, links) => listingMetadata(found, links, listing));
}

export default async function SiteProperty({ params }: Props) {
  const { address, slug } = await params;
  const { data: site } = await readSite(address);
  if (!site) return null;
  const listing = await readListing(address, slug);
  const links = siteLinks(siteBase(site.address));
  // `proxy.ts` gives it the status 404, before the page starts.
  if (!listing) return <PropertyGone site={site} links={links} />;
  if (!listing.data) return <SiteProblem problem={listing.problem} />;
  return <PropertyPage site={site} links={links} listing={listing.data} sendTo={{ address: site.address }} />;
}
