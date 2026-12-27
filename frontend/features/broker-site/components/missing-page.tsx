import { findSite, siteBase } from "@/lib/broker-site/base";
import { findOpenSite } from "../api/read-site";
import { siteLinks } from "../links";
import { PropertyGone } from "./property-page";
import { SiteFrame } from "./site-frame";
import { SiteProblem } from "./site-problem";

export async function findSiteOfProperty(pathname: string) {
  const asked = findSite({ pathname });
  if (!asked || !/^\/imoveis\/[^/]+$/.test(asked.path)) return undefined;
  return findOpenSite(asked.address);
}

export async function MissingPage({ pathname }: { pathname: string }) {
  const { data: site, problem = "missing" } = (await findSiteOfProperty(pathname)) ?? {};
  if (!site) {
    return (
      <main>
        <SiteProblem problem={problem} />
      </main>
    );
  }
  const links = siteLinks(siteBase(site.address));
  return (
    <SiteFrame site={site} links={links}>
      <PropertyGone site={site} links={links} />
    </SiteFrame>
  );
}
