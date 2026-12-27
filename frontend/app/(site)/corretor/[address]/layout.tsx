import { readSite } from "@/features/broker-site/api/read-site";
import { SiteFrame } from "@/features/broker-site/components/site-frame";
import { SiteProblem } from "@/features/broker-site/components/site-problem";
import { siteLinks } from "@/features/broker-site/links";
import { siteBase } from "@/lib/broker-site/base";

type Props = { params: Promise<{ address: string }>; children: React.ReactNode };

export default async function BrokerSiteLayout({ params, children }: Props) {
  const { data: site, problem } = await readSite((await params).address);
  if (problem) {
    return (
      <main>
        <SiteProblem problem={problem} />
      </main>
    );
  }
  return (
    <SiteFrame site={site} links={siteLinks(siteBase(site.address))}>
      {children}
    </SiteFrame>
  );
}
