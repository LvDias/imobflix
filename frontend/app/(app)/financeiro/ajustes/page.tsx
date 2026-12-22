import type { Metadata } from "next";
import { SettingsPage } from "@/features/finance/settings/components/settings-page";

export const metadata: Metadata = { title: "Ajustes" };

export default function Page() {
  return <SettingsPage />;
}
