import type { Metadata } from "next";
import { SignUpPage } from "@/features/sign-up/components/sign-up-page";

export const metadata: Metadata = { title: "Fazer cadastro" };

export default function Page() {
  return <SignUpPage />;
}
