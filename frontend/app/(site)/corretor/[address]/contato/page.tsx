import type { Metadata } from "next";
import { readSite } from "@/features/broker-site/api/read-site";
import { ContactPage } from "@/features/broker-site/components/contact-page";
import { siteLinks } from "@/features/broker-site/links";
import { contactMetadata, siteMetadata } from "@/features/broker-site/metadata";
import { siteBase } from "@/lib/broker-site/base";

type Props = { params: Promise<{ address: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  return siteMetadata(await readSite((await params).address), contactMetadata);
}

export default async function SiteContact({ params }: Props) {
  const { data: site } = await readSite((await params).address);
  if (!site) return null;
  return <ContactPage site={site} links={siteLinks(siteBase(site.address))} sendTo={{ address: site.address }} />;
}
