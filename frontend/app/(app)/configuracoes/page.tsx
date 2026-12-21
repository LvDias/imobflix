import type { Metadata } from "next";
import { SettingsPage } from "@/components/shared/settings-page";

export const metadata: Metadata = { title: "Configurações" };

export default function Page() {
  return <SettingsPage />;
}
