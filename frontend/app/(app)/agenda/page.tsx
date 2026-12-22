import type { Metadata } from "next";
import { Suspense } from "react";
import { AgendaPage } from "@/features/customers/agenda/components/agenda-page";

export const metadata: Metadata = { title: "Agenda" };

export default function Page() {
  return (
    <Suspense>
      <AgendaPage />
    </Suspense>
  );
}
