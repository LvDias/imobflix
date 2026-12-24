import type { Metadata } from "next";
import { ChargesPage } from "@/features/finance/charges/components/charges-page";

export const metadata: Metadata = { title: "Cobranças" };

export default function Page() {
  return <ChargesPage />;
}
