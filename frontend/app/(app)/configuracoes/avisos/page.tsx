import type { Metadata } from "next";
import { RemindersPage } from "@/features/customers/agenda/components/reminders-page";

export const metadata: Metadata = { title: "Avisos da agenda" };

export default function Page() {
  return <RemindersPage />;
}
