import type { Metadata } from "next";
import { LegalPage } from "@/components/shared/legal-page";

export const metadata: Metadata = { title: "Política de privacidade" };

export default function Page() {
  return <LegalPage title="Política de privacidade" other={{ label: "Termos de uso", href: "/termos" }} />;
}
