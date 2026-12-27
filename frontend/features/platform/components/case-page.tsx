"use client";

import { useState } from "react";
import { TriangleAlert } from "lucide-react";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCreciCase, type CreciCase } from "../api/use-checks";
import { AreaLink, BackToQueue, queuePath } from "./area-link";
import { CardSection } from "./card-section";
import { CaseHistory } from "./case-history";
import { hasStatus, stateText, tooMany } from "./check-texts";
import { Council } from "./council";
import { Decision } from "./decision";
import { ProfileData } from "./profile-data";

export function CasePage({ id }: { id: string }) {
  const { data: check, error, isError, isFetching, refetch } = useCreciCase(id);
  if (isError) {
    const isMissing = hasStatus(error, 404);
    const isTooMany = hasStatus(error, 429);
    return (
      <div className="space-y-6">
        <PageHeader title="Conferência" before={<BackToQueue />} />
        {isMissing ? (
          <div className="space-y-4">
            <p>Este pedido não existe mais.</p>
            <Button asChild variant="outline" className="h-11">
              <AreaLink href={queuePath}>Voltar para a lista</AreaLink>
            </Button>
          </div>
        ) : (
          <ErrorState
            description={isTooMany ? tooMany("Muitos pedidos abertos em pouco tempo", error) : "Não foi possível abrir este pedido."}
            retrying={isFetching}
            onRetry={() => void refetch()}
          />
        )}
      </div>
    );
  }
  if (!check) {
    return (
      <Delayed>
        <div aria-busy="true" className="space-y-6">
          <span className="sr-only">Carregando pedido…</span>
          <Skeleton className="h-8 w-64 max-w-full" />
          <Skeleton className="h-64 w-full" />
        </div>
      </Delayed>
    );
  }
  // Another version is another request: the photo that was open and what was seen belong to the one before.
  return <Case key={check.version} check={check} onReload={refetch} />;
}

function Case({ check, onReload }: { check: CreciCase; onReload: () => Promise<unknown> }) {
  // Only the photo on this screen proves it: `is_card_opened` may be of another day, or of another tab.
  const [hasSeenCard, setHasSeenCard] = useState(false);
  const isWaiting = check.state === "waiting";
  const isForMe = !check.is_own;
  const parts = ["Dados do perfil", isForMe && isWaiting && "Carteira", isForMe && "Conselho", isForMe && "Decisão"].filter(Boolean);
  const titleOf = (part: string) => `${parts.indexOf(part) + 1}. ${part}`;
  return (
    <div className="space-y-6">
      <PageHeader title={check.full_name} description={stateText(check)} before={<BackToQueue />} />
      {check.is_own && <Sign>É o seu CRECI. Outra pessoa da equipe precisa conferir.</Sign>}
      {check.same_number && (
        <Sign>
          Outra pessoa já foi conferida com este número. Pode ser normal em uma empresa. Em uma pessoa, confira com mais cuidado.
        </Sign>
      )}
      {check.was_refused_or_suspended && <Sign>Já recusamos ou suspendemos esta pessoa antes. Veja o histórico.</Sign>}
      {check.same_document_refused && (
        <Sign>Outro login com este CPF ou CNPJ já foi recusado ou suspenso. Pode ser de outra pessoa.</Sign>
      )}
      <div className="grid gap-6 lg:grid-cols-2">
        <ProfileData title={titleOf("Dados do perfil")} check={check} />
        {isForMe && isWaiting && (
          <CardSection title={titleOf("Carteira")} check={check} onSeen={() => setHasSeenCard(true)} onReload={onReload} />
        )}
      </div>
      {isForMe && <Council title={titleOf("Conselho")} state={check.creci_state} />}
      {isForMe && <Decision title={titleOf("Decisão")} check={check} hasSeenCard={hasSeenCard} onReload={onReload} />}
      <CaseHistory events={check.history} />
    </div>
  );
}

// Read in its place, after the title, and not as an interruption.
function Sign({ children }: { children: React.ReactNode }) {
  return (
    <Alert role={undefined}>
      <TriangleAlert aria-hidden />
      <AlertDescription className="text-foreground">{children}</AlertDescription>
    </Alert>
  );
}
