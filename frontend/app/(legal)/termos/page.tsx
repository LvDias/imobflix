import type { Metadata } from "next";
import { LegalInForce } from "@/components/shared/legal-document";

export const metadata: Metadata = { title: "Termos de uso" };

export default function Page() {
  return <LegalInForce document="terms" />;
}
