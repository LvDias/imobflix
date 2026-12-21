import type { Metadata } from "next";
import { LegalPage } from "@/components/shared/legal-page";

export const metadata: Metadata = { title: "Termos de uso" };

export default function Page() {
  return <LegalPage title="Termos de uso" other={{ label: "Política de privacidade", href: "/privacidade" }} />;
}
