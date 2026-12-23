import type { Metadata } from "next";
import { CommissionsPage } from "@/features/finance/commissions/components/commissions-page";

export const metadata: Metadata = { title: "Comissões" };

export default function Page() {
  return <CommissionsPage />;
}
