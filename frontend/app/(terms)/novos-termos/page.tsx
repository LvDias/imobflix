import type { Metadata } from "next";
import { TermsPage } from "@/features/terms/components/terms-page";

export const metadata: Metadata = { title: "Novos Termos e Política de privacidade" };

export default function Page() {
  return <TermsPage />;
}
