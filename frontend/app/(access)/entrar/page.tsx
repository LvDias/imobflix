import type { Metadata } from "next";
import { SignInPage } from "@/features/session/components/sign-in-page";

export const metadata: Metadata = { title: "Entrar" };

export default function Page() {
  return <SignInPage />;
}
