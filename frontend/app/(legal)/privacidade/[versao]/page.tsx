import type { Metadata } from "next";
import { Suspense } from "react";
import { LegalOfVersion } from "@/components/shared/legal-document";

export const metadata: Metadata = { title: "Política de privacidade" };

export default function Page({ params }: { params: Promise<{ versao: string }> }) {
  return (
    <Suspense>
      {params.then(({ versao }) => (
        <LegalOfVersion document="privacy" number={versao} />
      ))}
    </Suspense>
  );
}
