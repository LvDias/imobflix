import type { Metadata } from "next";
import { PropertyGallery } from "@/e2e/property-gallery";

export const metadata: Metadata = { title: "Seções do imóvel" };

export default function Page() {
  return <PropertyGallery />;
}
