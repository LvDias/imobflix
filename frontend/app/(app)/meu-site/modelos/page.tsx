import type { Metadata } from "next";
import { siteDisplayFont } from "@/app/(site)/fonts/display";
import { SiteOnly } from "@/components/shared/page-permission";
import { TemplatesPage } from "@/features/broker-site/templates/templates-page";
import "@/features/broker-site/site.css";

export const metadata: Metadata = { title: "Modelos" };

export default function Page() {
  return (
    <SiteOnly title="Modelos">
      <TemplatesPage siteClassName={siteDisplayFont.variable} />
    </SiteOnly>
  );
}
