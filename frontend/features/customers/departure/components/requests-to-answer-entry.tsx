"use client";

import Link from "next/link";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { returnPath } from "@/lib/session";
import { useRequestsToAnswer } from "../api/use-requests-to-answer";
import { requestsToAnswerPath } from "./request-texts";
import { titleRef } from "./title-ref";

// In the page of the new terms, above the acceptance: silence erases, whether the person accepts or not.
export function RequestsToAnswerEntry() {
  const { data, isError, isFetching, refetch } = useRequestsToAnswer();
  if (data?.data.length) {
    return (
      <Card className="gap-3 p-4 text-sm">
        <p>Um cliente pediu para apagar ou corrigir dados. Você pode responder antes de aceitar.</p>
        <Button asChild variant="outline" className="h-11 self-start md:h-9">
          <Link href={requestsToAnswerPath(returnPath(window.location.search))}>Ver pedidos</Link>
        </Button>
      </Card>
    );
  }
  if (!isError) return null;
  return (
    <LoadFailure
      retrying={isFetching}
      onRetry={() => {
        titleRef.current?.focus();
        void refetch();
      }}
    >
      Não foi possível verificar se um cliente espera a sua resposta. Pode haver um pedido com prazo.
    </LoadFailure>
  );
}
