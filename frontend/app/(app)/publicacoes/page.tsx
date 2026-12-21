import type { Metadata } from "next";
import { PlaceholderPage } from "@/components/shared/placeholder-page";

export const metadata: Metadata = { title: "Publicações" };

export default function Page() {
  return <PlaceholderPage href="/publicacoes" />;
}
