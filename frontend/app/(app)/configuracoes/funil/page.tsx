import type { Metadata } from "next";
import { FunnelPage } from "@/features/customers/settings/components/funnel-page";

export const metadata: Metadata = { title: "Funil e etiquetas" };

export default function Page() {
  return <FunnelPage />;
}
