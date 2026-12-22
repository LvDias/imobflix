import type { Metadata } from "next";
import { FinanceGallery } from "@/e2e/finance-gallery";

export const metadata: Metadata = { title: "Componentes" };

export default function Page() {
  return <FinanceGallery />;
}
