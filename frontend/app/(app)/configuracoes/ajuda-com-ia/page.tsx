import type { Metadata } from "next";
import { AssistantPage } from "@/features/assistant/components/assistant-page";

// Does not name the chat: not every account has it, and only the API knows.
export const metadata: Metadata = { title: "Configurações" };

export default function Page() {
  return <AssistantPage />;
}
