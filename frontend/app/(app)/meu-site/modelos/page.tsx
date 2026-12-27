import type { Metadata } from "next";
import { SiteOnly } from "@/components/shared/page-permission";
import { TemplatesPage } from "@/features/broker-site/templates/templates-page";

export const metadata: Metadata = { title: "Modelos" };

export default function Page() {
  return (
    <SiteOnly title="Modelos">
      <TemplatesPage />
    </SiteOnly>
  );
}
