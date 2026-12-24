import type { Metadata } from "next";
import { AppShell } from "@/components/shared/app-shell";
import { PageNotFound } from "@/components/shared/page-not-found";

export const metadata: Metadata = { title: "Página não encontrada" };

export default function NotFound() {
  return (
    <AppShell>
      <PageNotFound />
    </AppShell>
  );
}
