import type { Metadata } from "next";
import { cookies } from "next/headers";
import { redirect } from "next/navigation";
import { Suspense } from "react";
import { Delayed } from "@/components/shared/delayed";
import { Skeleton } from "@/components/ui/skeleton";
import { SecondStepPage } from "@/features/second-step/components/second-step-page";
import { returnPath, signInPath } from "@/lib/session";

export const metadata: Metadata = { title: "Verificação em duas etapas" };

type Props = { searchParams: Promise<{ voltar?: string | string[] }> };

export default function Page({ searchParams }: Props) {
  return (
    <Suspense fallback={<Loading />}>
      <PendingSecondStep searchParams={searchParams} />
    </Suspense>
  );
}

async function PendingSecondStep({ searchParams }: Props) {
  const [{ voltar }, cookieStore] = await Promise.all([searchParams, cookies()]);
  const returnTo = returnPath(`?${new URLSearchParams({ voltar: String(voltar ?? "") })}`);
  if (!cookieStore.has("__Host-second_step")) redirect(signInPath({ notice: "entre-de-novo", returnTo }));
  return <SecondStepPage returnTo={returnTo} />;
}

function Loading() {
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-6">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-8 w-48" />
        <Skeleton className="h-11 w-full" />
        <Skeleton className="h-11 w-full" />
      </div>
    </Delayed>
  );
}
