import type { Metadata } from "next";
import { TermsExample } from "@/e2e/terms-example";

export const metadata: Metadata = { title: "Novos Termos e Política de privacidade" };

export default function Page() {
  return <TermsExample />;
}
