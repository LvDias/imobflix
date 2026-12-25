import type { Metadata } from "next";
import { RequestsToAnswerPage } from "@/features/customers/departure/components/requests-to-answer-page";

export const metadata: Metadata = { title: "Pedidos de clientes" };

export default function Page() {
  return <RequestsToAnswerPage />;
}
