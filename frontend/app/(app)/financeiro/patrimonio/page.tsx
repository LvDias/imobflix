import type { Metadata } from "next";
import { NetWorthPage } from "@/features/finance/debts/components/net-worth-page";

export const metadata: Metadata = { title: "Patrimônio" };

export default function Page() {
  return <NetWorthPage />;
}
