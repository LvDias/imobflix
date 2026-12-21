import type { Metadata } from "next";
import { PlanPage } from "@/features/billing/components/plan-page";

export const metadata: Metadata = { title: "Plano e uso" };

export default function Page() {
  return <PlanPage />;
}
