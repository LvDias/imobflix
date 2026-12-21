import type { Metadata } from "next";
import { ComponentGallery } from "@/e2e/component-gallery";

export const metadata: Metadata = { title: "Componentes" };

export default function Page() {
  return <ComponentGallery />;
}
