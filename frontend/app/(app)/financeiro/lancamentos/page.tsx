import type { Metadata } from "next";
import { EntriesPage } from "@/features/finance/entries/components/entries-page";

export const metadata: Metadata = { title: "Lançamentos" };

export default function Page() {
  return <EntriesPage />;
}
