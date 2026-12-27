import { siteDisplayFont } from "./fonts/display";
import "@/features/broker-site/site.css";

export default function SiteLayout({ children }: { children: React.ReactNode }) {
  return <div className={`site ${siteDisplayFont.variable}`}>{children}</div>;
}
