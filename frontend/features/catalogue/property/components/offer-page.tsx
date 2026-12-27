"use client";

import { Building2 } from "lucide-react";
import Link from "next/link";
import { BackLink } from "@/components/shared/back-link";
import { CopyButton } from "@/components/shared/copy-button";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { PageHeader } from "@/components/shared/page-header";
import { useRefusal } from "@/components/shared/use-refused-record";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { LimitMessage } from "../../shared/components/limit-message";
import { isLimit } from "../../shared/text";
import { useOffer, type Offer } from "../api/use-offer";
import { AddressBlock } from "./address-block";
import { OfferView } from "./offer-view";

const back = <BackLink href="/imoveis/catalogo">Catálogo</BackLink>;
// Says nothing of the property, also in the title.
const Untold = ({ children }: { children: React.ReactNode }) => (
  <div className="space-y-6">
    <PageHeader title="Imóvel do catálogo" before={back} />
    {children}
  </div>
);

// Out, closed, not for this account or never there: always the same words.
function NotInCatalogue() {
  return (
    <Untold>
      <EmptyState
        icon={Building2}
        title="Este imóvel não está no catálogo."
        description="Ele pode ter saído ou não estar disponível para você."
        action={
          <Button asChild variant="outline" className="h-11 md:h-9">
            <Link href="/imoveis/catalogo">Ver o catálogo</Link>
          </Button>
        }
      />
    </Untold>
  );
}

const isId = (text: string) => /^[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}$/i.test(text);

export function OfferPage({ id }: { id: string }) {
  const query = useOffer(id, isId(id));
  const refusal = useRefusal(id, query);
  const { data: offer, error, isFetching, refetch } = query;
  const retry = { retrying: isFetching, onRetry: () => void refetch() };
  // A 404 of anybody else on the way reads the same: what is on the screen may not be there any more.
  if (!isId(id) || refusal || (error instanceof ApiError && error.status === 404)) return <NotInCatalogue />;
  if (!offer) {
    return (
      <Untold>
        {!error && <LoadingRows rows={6} />}
        {isLimit(error) && <LimitMessage error={error} of="offer" {...retry} />}
        {error && !isLimit(error) && <ErrorState description="Não foi possível carregar este imóvel." {...retry} />}
      </Untold>
    );
  }
  return (
    <div className="space-y-6">
      {offer.is_mine && <OwnBar offer={offer} />}
      <PageHeader
        title={offer.title}
        before={back}
        details={
          <div className="flex flex-wrap items-center gap-x-3 gap-y-2 pt-1 text-sm">
            <p className="tabular-nums">Código {offer.code}</p>
            <CopyButton text={offer.code}>Copiar código</CopyButton>
          </div>
        }
      />
      {query.isRefetchError && <LoadFailure {...retry}>Não foi possível atualizar este imóvel.</LoadFailure>}
      <OfferView offer={offer}>
        <AddressBlock offer={offer} />
      </OfferView>
    </div>
  );
}

const outTexts: Record<Offer["holds"][number], string> = {
  sold: "vendido",
  rented: "alugado",
  off_market: "fora do mercado",
  no_authorization: "sem autorização de venda",
  authorization_without_file: "falta o arquivo assinado",
  partners_not_confirmed: "confirme a autorização",
  no_price: "sem preço de venda",
  no_photo: "sem foto",
  not_checked: "falta conferir",
  held: "em análise pelo Imobflix",
  restored: "confirme para voltar",
};

function OwnBar({ offer: { holds } }: { offer: Offer }) {
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b bg-background py-3 text-sm large-text:static! [@media(min-height:600px)]:sticky [@media(min-height:600px)]:top-14 [@media(min-height:600px)]:z-30 lg:[@media(min-height:600px)]:top-0">
      <div className="min-w-0 flex-1 basis-60">
        <p>É assim que outros corretores veem o seu imóvel.</p>
        {holds.length > 0 && <p>Fora do catálogo agora: {holds.map((hold) => outTexts[hold]).join(", ")}.</p>}
      </div>
      <Button asChild variant="outline" className="h-11 md:h-9">
        <Link href="/imoveis/catalogo/meus">Editar</Link>
      </Button>
    </div>
  );
}
