import { siteDisplayFont } from "@/app/(site)/fonts/display";
import { SiteOnly } from "@/components/shared/page-permission";
import { PreviewShell } from "@/features/broker-site/preview/preview-shell";
import "@/features/broker-site/site.css";

export default function Layout({ children }: { children: React.ReactNode }) {
  return (
    <SiteOnly title="Prévia">
      <PreviewShell>
        <div className={`site ${siteDisplayFont.variable}`}>{children}</div>
      </PreviewShell>
    </SiteOnly>
  );
}
