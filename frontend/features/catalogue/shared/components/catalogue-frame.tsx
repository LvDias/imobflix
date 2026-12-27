"use client";

import { useQueryClient } from "@tanstack/react-query";
import { usePathname, useRouter } from "next/navigation";
import { useEffect, useRef } from "react";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { ErrorState } from "@/components/shared/error-state";
import { LoadingRows } from "@/components/shared/loading-rows";
import { MenuCount } from "@/components/shared/menu-count";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { PageNotFound } from "@/components/shared/page-not-found";
import { useRefusal } from "@/components/shared/use-refused-record";
import { ViewLink } from "@/components/shared/view-link";
import {
  catalogueKey,
  participationKey,
  useCatalogueAccess,
  useCatalogueNotices,
  useParticipation,
  type Participation,
} from "../api/use-catalogue";
import { CatalogueWatch } from "./catalogue-watch";
import { ClosedBlock } from "./closed-block";
import { EnterForm } from "./enter-form";

const listPath = "/imoveis/catalogo";
const minePath = `${listPath}/meus`;
const requestsPath = `${listPath}/pedidos`;

function Areas({ pathname }: { pathname: string }) {
  const { canWrite } = useCatalogueAccess();
  const waiting = useCatalogueNotices(canWrite).data?.waiting_requests;
  return (
    <nav aria-label="Partes do catálogo" className="flex flex-wrap border-b">
      <ViewLink href={listPath} active={pathname === listPath}>
        Encontrar
      </ViewLink>
      <ViewLink href={minePath} active={pathname === minePath}>
        Meus no catálogo
      </ViewLink>
      {canWrite && (
        <ViewLink href={requestsPath} active={pathname === requestsPath}>
          <span>
            Pedidos de endereço
            <MenuCount count={waiting} />
          </span>
        </ViewLink>
      )}
    </nav>
  );
}

function titleOf(participation: Participation | undefined, canWrite: boolean) {
  const asksForRules =
    canWrite && participation && !participation.is_open && !participation.is_blocked && participation.missing.length === 0;
  if (!asksForRules) return "Catálogo";
  return typeof participation.accepted_rules_version === "number" ? "As regras do catálogo mudaram" : "Entre no catálogo";
}

// Around every page of the catalogue: nothing of anybody is asked for before the account takes part. `areas`: the links of
// Imóveis, which are of another feature.
export function CatalogueFrame({ areas, children }: { areas: React.ReactNode; children: React.ReactNode }) {
  const pathname = usePathname();
  const router = useRouter();
  const queryClient = useQueryClient();
  const headingRef = useRef<HTMLHeadingElement>(null);
  // Also when the answer was lost, and a later reading says that it was saved.
  const isEntering = useRef(false);
  const { canWrite } = useCatalogueAccess();
  const query = useParticipation();
  const refusal = useRefusal("participation", query);
  const participation = refusal ? undefined : query.data;
  const isOpen = participation?.is_open === true;
  const isShut = Boolean(refusal) || participation?.is_open === false;
  // The page of a property has its own title.
  const hasTitle = !isOpen || [listPath, minePath, requestsPath].includes(pathname);

  // What the pages read while it was open.
  useEffect(() => {
    if (isShut) dropLeftBehind(queryClient, catalogueKey, ({ queryKey }) => queryKey[1] !== participationKey[1]);
  }, [isShut, queryClient]);

  useEffect(() => {
    if (!isEntering.current || !isOpen) return;
    if (pathname !== listPath) return router.push(listPath);
    isEntering.current = false;
    headingRef.current?.focus();
  }, [isOpen, pathname, router]);

  function closed() {
    if (query.isLoadingError) {
      return (
        <ErrorState
          description="Não foi possível carregar o catálogo."
          retrying={query.isFetching}
          onRetry={() => void query.refetch()}
        />
      );
    }
    if (!participation) return <LoadingRows />;
    if (participation.is_blocked || participation.missing.length > 0) return <ClosedBlock participation={participation} />;
    if (!canWrite) return <p className="text-sm">O titular ou um administrador precisa entrar no catálogo primeiro.</p>;
    return (
      <EnterForm
        participation={participation}
        onSend={() => {
          isEntering.current = true;
        }}
      />
    );
  }

  return (
    <div className="space-y-6">
      <CatalogueWatch />
      {refusal === "gone" && <PageNotFound />}
      {refusal === "forbidden" && (
        <>
          <PageHeader title="Imóveis" />
          <ErrorState {...pageForbidden} />
        </>
      )}
      {!refusal && hasTitle && (
        <>
          <PageHeader title="Imóveis" />
          {areas}
          <div className="space-y-2">
            <h2 ref={headingRef} tabIndex={-1} className="scroll-mt-24 text-lg font-semibold">
              {titleOf(participation, canWrite)}
            </h2>
            {isOpen && <Areas pathname={pathname} />}
          </div>
        </>
      )}
      {!refusal && !isOpen && closed()}
      {/* Always in this place: moved, the pages that Next keeps would start again. */}
      {isOpen && children}
    </div>
  );
}
