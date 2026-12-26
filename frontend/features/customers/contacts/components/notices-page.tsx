"use client";

import { Bell } from "lucide-react";
import Link from "next/link";
import { parseAsInteger, parseAsString, useQueryState } from "nuqs";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import {
  noticesPerPage,
  useMarkSeen,
  useOwnerNotices,
  type OwnerNotice,
} from "@/features/customers/shared/api/use-owner-notices";
import { useReadsInAgency } from "@/features/customers/shared/api/use-ownership";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { DealLink } from "@/features/customers/shared/components/deal-link";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { MemberName, MemberNamesFailure } from "@/features/customers/shared/components/member-name";
import { noticeMoment, NoticeSubject, noticeTitle } from "@/features/customers/shared/components/owner-notice";
import { ApiError } from "@/lib/api/client";
import { BackToCustomers, RequestsAndNotices } from "./requests-and-notices";

const focusTitle = () => document.querySelector("h1")?.focus();

export function NoticesPage() {
  const [pagina, setPagina] = useQueryState("pagina", parseAsInteger.withDefault(1));
  const page = Math.max(1, pagina);
  const query = useOwnerNotices(page);
  const forbidden = !useReadsInAgency() || (query.error instanceof ApiError && query.error.status === 403);
  const hasProperties = usePropertyAccess().canRead;
  const total = query.data?.meta.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / noticesPerPage));
  const notices = query.data?.data ?? [];
  const isPastTheEnd = query.isSuccess && !query.isFetching && page > totalPages;

  useEffect(() => {
    if (isPastTheEnd) void setPagina(totalPages === 1 ? null : totalPages);
  }, [isPastTheEnd, setPagina, totalPages]);

  function retry() {
    focusTitle();
    void query.refetch();
  }

  return (
    <div className="space-y-6">
      <PageHeader
        title={hasProperties ? "Avisos" : "Avisos sobre os seus clientes"}
        description={
          forbidden
            ? undefined
            : hasProperties
              ? "O que outras pessoas fizeram em clientes que você trouxe, em imóveis seus e em pedidos sobre eles."
              : "O que outras pessoas fizeram em clientes que você trouxe e em pedidos de que você participa."
        }
        before={<BackToCustomers />}
      />
      {forbidden ? (
        <ErrorState {...pageForbidden} />
      ) : (
        <>
          <RequestsAndNotices active="notices" />
          {query.isPending && <LoadingRows rows={6} />}
          {query.isLoadingError && (
            <ErrorState
              description="Não foi possível carregar os avisos."
              retrying={query.isFetching}
              onRetry={retry}
            />
          )}
          {query.isRefetchError && (
            <LoadFailure retrying={query.isFetching} onRetry={retry}>
              Não foi possível atualizar os avisos.
            </LoadFailure>
          )}
          {query.isSuccess && total === 0 && !query.isFetching && (
            <EmptyState
              icon={Bell}
              title="Nenhum aviso ainda"
              description={`Quando outra pessoa mudar um cliente que você trouxe${hasProperties ? " ou um imóvel seu" : ""}, o aviso aparece aqui.`}
              action={
                <Button asChild variant="outline" className="h-11 md:h-9">
                  <Link href="/clientes">Ver clientes</Link>
                </Button>
              }
            />
          )}
          {notices.length > 0 && (
            <div className="space-y-4">
              <Notices key={page} notices={notices} />
              {total > noticesPerPage && (
                <Pagination
                  page={page}
                  totalPages={totalPages}
                  total={total}
                  onPageChange={(next) => {
                    void setPagina(next === 1 ? null : next, { history: "push" });
                    focusTitle();
                  }}
                />
              )}
              {/* Last: it may arrive late, and must not move a link that is being pressed. */}
              {notices.some(({ actor_id }) => actor_id) && <MemberNamesFailure focusTitle={focusTitle} />}
            </div>
          )}
        </>
      )}
    </div>
  );
}

function Notices({ notices }: { notices: OwnerNotice[] }) {
  const { mutate: markSeen } = useMarkSeen();
  // While the link of the e-mail asks which account to open, this list is behind the question.
  const [linkedAccount] = useQueryState("conta", parseAsString);
  const isBehindQuestion = linkedAccount !== null;
  // "Novo" stays while the person reads, also after the notice is marked.
  const [shownAsNew, setShownAsNew] = useState<string[]>([]);
  const sent = useRef(new Set<string>());
  const unseen = notices.filter(({ is_seen }) => !is_seen).map(({ id }) => id);
  const added = unseen.filter((id) => !shownAsNew.includes(id));
  if (added.length > 0) setShownAsNew([...shownAsNew, ...added]);

  const send = useEffectEvent(() => {
    const ids = unseen.filter((id) => !sent.current.has(id));
    if (isBehindQuestion || document.visibilityState !== "visible" || ids.length === 0) return;
    // A failure is not told: they stay new and go again on the next visit.
    for (const id of ids) sent.current.add(id);
    markSeen(ids);
  });
  // Next keeps the page when the person leaves it: coming back is a new visit.
  useEffect(() => {
    const ids = sent.current;
    return () => {
      ids.clear();
      setShownAsNew([]);
    };
  }, []);
  const unseenIds = unseen.join();
  useEffect(() => send(), [unseenIds, isBehindQuestion]);
  useEffect(() => {
    const onVisible = () => send();
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  }, []);

  return (
    <>
      {notices.some(({ about }) => previousValues(about?.previous).length > 0) && (
        <p className="text-sm text-muted-foreground">
          Os valores anteriores somem se o cliente passar para a imobiliária ou tiver os dados apagados.
        </p>
      )}
      <Card className="py-0">
        <ul className="divide-y">
          {notices.map((notice) => (
            <Notice key={notice.id} notice={notice} isNew={shownAsNew.includes(notice.id)} />
          ))}
        </ul>
      </Card>
    </>
  );
}

// Where the page of requests lists the one of each notice.
const endings: Partial<Record<OwnerNotice["kind"], string>> = {
  erasure_applied: "?situacao=dados-apagados",
  erasure_cancelled: "?situacao=cancelados",
  erasure_fallen: "?situacao=encerrados-sem-documento",
};

type Previous = NonNullable<OwnerNotice["about"]>["previous"];
const previousLabels = { name: "Nome", whatsapp: "WhatsApp", email: "E-mail" };

function previousValues(previous: Previous) {
  return (Object.keys(previousLabels) as (keyof typeof previousLabels)[]).flatMap((field) => {
    const value = previous?.[field];
    return value ? { label: previousLabels[field], value: field === "whatsapp" ? formatInternationalPhone(value) : value } : [];
  });
}

function Notice({ notice, isNew }: { notice: OwnerNotice; isNew: boolean }) {
  const { kind, about, left_deal, waits_in_departures } = notice;
  const previous = previousValues(about?.previous);
  return (
    <li className="space-y-2 p-4 text-sm wrap-anywhere">
      <p className="font-semibold">
        {isNew && <><Badge className="mr-1 align-middle">Novo</Badge>{" "}</>}
        {noticeTitle(notice)}
      </p>
      <div className="flex flex-col gap-x-4 gap-y-1 lg:flex-row lg:flex-wrap">
        <NoticeSubject notice={notice} />
        {about && kind.startsWith("deal_") && (
          about.deal ? (
            <span className="flex *:inline-flex *:min-h-11 *:items-center md:*:min-h-0"><DealLink deal={about.deal} /></span>
          ) : (
            <span className="text-muted-foreground">Negócio que você não acompanha mais</span>
          )
        )}
        {kind.startsWith("erasure_") && !waits_in_departures && (
          <Link
            href={`/clientes/apagamentos${endings[kind] ?? ""}`}
            className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
          >
            Ver pedido
          </Link>
        )}
      </div>
      {kind === "erasure_question" && (
        <p>Um negócio foi fechado depois do pedido. Enquanto ninguém responder, nada é apagado.</p>
      )}
      {kind === "erasure_items" && <p>Enquanto ninguém conferir, nada é apagado.</p>}
      {left_deal && <p>Você não é mais responsável por este negócio.</p>}
      {previous.length > 0 && (
        <dl className="space-y-1">
          {previous.map(({ label, value }) => (
            <div key={label} className="flex flex-wrap gap-x-1">
              <dt>{label} {kind === "contact_merged" ? "que ficou de fora" : "anterior"}:</dt>
              <dd>{value}</dd>
            </div>
          ))}
        </dl>
      )}
      <p className="text-muted-foreground">
        <Actor id={notice.actor_id} /> · <time dateTime={notice.occurred_at}>{noticeMoment(notice)}</time>
      </p>
    </li>
  );
}

// No one: a request that was cancelled by another change.
function Actor({ id }: { id?: string | null }) {
  return id ? <MemberName id={id} /> : "Sistema";
}
