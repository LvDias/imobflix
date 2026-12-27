import type { Metadata } from "next";
import { headers } from "next/headers";
import { findSiteOfProperty, MissingPage } from "@/features/broker-site/components/missing-page";
import { brandName } from "@/lib/brand";
import { listingMetadata, siteMetadata } from "@/features/broker-site/metadata";
import SiteLayout from "./(site)/layout";
import RootLayout, { metadata as appMetadata } from "./layout";
import NotFound, { metadata as notFoundMetadata } from "./not-found";

export const instant = false;

const askedOfSite = async () => (await headers()).get("x-site-page");

export async function generateMetadata(): Promise<Metadata> {
  const pathname = await askedOfSite();
  if (!pathname) return { ...appMetadata, title: `${notFoundMetadata.title} · ${brandName}` };
  const reading = await findSiteOfProperty(pathname);
  if (!reading?.data) return { title: "Esta página não está disponível." };
  return siteMetadata(reading, (site, links) => listingMetadata(site, links));
}

export default async function GlobalNotFound() {
  const pathname = await askedOfSite();
  return (
    <RootLayout>
      {pathname ? (
        <SiteLayout>
          <MissingPage pathname={pathname} />
        </SiteLayout>
      ) : (
        <NotFound />
      )}
    </RootLayout>
  );
}
