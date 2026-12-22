import type { Metadata } from "next";
import { ResetPage } from "@/features/recovery/components/reset-page";

export const metadata: Metadata = { title: "Criar nova senha" };

export default function Page() {
  return <ResetPage />;
}
