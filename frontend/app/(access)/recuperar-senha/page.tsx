import type { Metadata } from "next";
import { RequestPage } from "@/features/recovery/components/request-page";

export const metadata: Metadata = { title: "Recuperar senha" };

export default function Page() {
  return <RequestPage />;
}
