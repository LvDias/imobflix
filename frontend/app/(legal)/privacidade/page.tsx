import type { Metadata } from "next";
import { LegalInForce } from "@/components/shared/legal-document";

export const metadata: Metadata = { title: "Política de privacidade" };

export default function Page() {
  return <LegalInForce document="privacy" />;
}
