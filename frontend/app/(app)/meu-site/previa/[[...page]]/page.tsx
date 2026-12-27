import type { Metadata } from "next";
import { PreviewPage } from "@/features/broker-site/preview/preview-page";

export const metadata: Metadata = { title: "Prévia do site" };

export default function Page() {
  return <PreviewPage />;
}
