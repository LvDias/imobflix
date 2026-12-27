import type { Metadata } from "next";
import { readSite } from "@/features/broker-site/api/read-site";
import { AboutPage } from "@/features/broker-site/components/about-page";
import { siteLinks } from "@/features/broker-site/links";
import { aboutMetadata, siteMetadata } from "@/features/broker-site/metadata";
import { siteBase } from "@/lib/broker-site/base";

type Props = { params: Promise<{ address: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  return siteMetadata(await readSite((await params).address), aboutMetadata);
}

export default async function SiteAbout({ params }: Props) {
  const { data: site } = await readSite((await params).address);
  return site ? <AboutPage site={site} links={siteLinks(siteBase(site.address))} /> : null;
}
