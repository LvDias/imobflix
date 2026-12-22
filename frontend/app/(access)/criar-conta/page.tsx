import type { Metadata } from "next";
import { CreateWorkspacePage } from "@/features/workspace/components/create-workspace-page";

export const metadata: Metadata = { title: "Criar sua conta" };

export default function Page() {
  return <CreateWorkspacePage />;
}
