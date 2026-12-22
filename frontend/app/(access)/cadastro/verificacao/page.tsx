import type { Metadata } from "next";
import { VerificationPage } from "@/features/sign-up/components/verification-page";

export const metadata: Metadata = { title: "Confirme seu e-mail e seu celular" };

export default function Page() {
  return <VerificationPage />;
}
