import type { Metadata } from "next";
import { ImportPage } from "@/features/finance/import/components/import-page";

export const metadata: Metadata = { title: "Importar extrato" };

export default function Page() {
  return <ImportPage />;
}
