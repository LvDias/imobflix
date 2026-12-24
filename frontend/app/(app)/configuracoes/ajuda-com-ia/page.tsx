import type { Metadata } from "next";
import { AssistantPage } from "@/features/assistant/components/assistant-page";

// The name of the chat appears only after the API says that this account has it.
export const metadata: Metadata = { title: "Configurações" };

export default function Page() {
  return <AssistantPage />;
}
