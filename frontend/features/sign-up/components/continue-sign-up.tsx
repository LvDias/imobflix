"use client";

import { Info } from "lucide-react";
import Link from "next/link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { useCurrentSignUp } from "../api/use-sign-up";
import { linkClass } from "./link-class";

export function ContinueNotice() {
  return (
    <Alert role="status">
      <Info aria-hidden />
      <AlertDescription>
        <p>Você tem um cadastro em andamento.</p>
        <Link href="/cadastro/verificacao" className={`inline-flex min-h-11 items-center ${linkClass}`}>
          Continuar de onde parei
        </Link>
      </AlertDescription>
    </Alert>
  );
}

export function ContinueSignUp() {
  return useCurrentSignUp().isSuccess ? <ContinueNotice /> : null;
}
