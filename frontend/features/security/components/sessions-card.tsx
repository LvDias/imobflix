"use client";

import { LogOut, Monitor, Smartphone } from "lucide-react";
import { useIsMutating } from "@tanstack/react-query";
import { createParser, useQueryState } from "nuqs";
import { useEffect, useRef } from "react";
import { toast } from "sonner";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { failureText } from "@/components/shared/failure-text";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { Pagination } from "@/components/shared/pagination";
import { SignOutButton } from "@/components/shared/sign-out";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import { signOut } from "@/lib/session";
import {
  endSessionKey,
  sessionsPerPage,
  useEndSession,
  useReloadSessions,
  useSessions,
  type Session,
} from "../api/use-sessions";
import { EndAllSessions } from "./end-all-sessions";
import { buttonClass } from "./inline-form";
import { lastUse } from "./last-use";
import { SecurityRow } from "./security-row";

const pageParser = createParser({
  parse: (value) => (/^[1-9]\d{0,5}$/.test(value) ? Number(value) : null),
  serialize: String,
}).withDefault(1);

export function SessionsCard({ locked }: { locked: boolean }) {
  const [page, setPage] = useQueryState("pagina", pageParser);
  const { data, error, fetchStatus, isFetchedAfterMount, isFetching, isPlaceholderData, refetch } = useSessions(page);
  const isEnding = useIsMutating({ mutationKey: endSessionKey }) > 0;
  const headingRef = useRef<HTMLHeadingElement>(null);
  const totalPages = data ? Math.max(1, Math.ceil(data.meta.total / sessionsPerPage)) : 1;
  const beyondEnd = Boolean(data) && !isPlaceholderData && page > totalPages;

  useEffect(() => {
    if (beyondEnd) void setPage(totalPages, { history: "replace" });
  }, [beyondEnd, setPage, totalPages]);

  const focusHeading = () => headingRef.current?.focus();

  return (
    <SecurityRow
      id="sessoes"
      ref={headingRef}
      title="Aparelhos conectados"
      summary={data && (isFetchedAfterMount || fetchStatus === "idle") ? closedText(data.meta.total) : "Carregando…"}
      isHeld={error !== null}
      isBusy={isEnding}
      opensFor={page > 1 ? page : null}
    >
      <p className="text-sm text-muted-foreground">
        Aparelhos em que seu acesso está aberto. Uma sessão sem uso termina em 30 dias.
      </p>
      {error && (
        <ErrorState
          description="Não foi possível carregar suas sessões."
          retrying={isFetching}
          onRetry={() => {
            void refetch();
            focusHeading();
          }}
        />
      )}
      {!data && !error && <SessionsSkeleton />}
      {data && !error && !beyondEnd && (
        <>
          <ul className="divide-y border-y">
            {data.data.map((session) => (
              <SessionRow key={session.id} session={session} locked={locked} onLastEnded={focusHeading} />
            ))}
          </ul>
          {data.meta.total === 1 && <p className="text-sm">Nenhum outro aparelho conectado.</p>}
          {data.meta.total > sessionsPerPage && (
            <Pagination
              page={page}
              totalPages={totalPages}
              total={data.meta.total}
              onPageChange={(next) => {
                void setPage(next, { history: "push" });
                focusHeading();
              }}
            />
          )}
        </>
      )}
      <div className="space-y-2">
        <EndAllSessions locked={locked} headingRef={headingRef} />
        <p className="text-sm text-muted-foreground">
          Não reconhece um aparelho? Encerre a sessão e altere sua senha.
        </p>
      </div>
    </SecurityRow>
  );
}

const closedText = (total: number) => (total === 1 ? "Só este" : `${total}, com este`);

function SessionRow({
  session,
  locked,
  onLastEnded,
}: {
  session: Session;
  locked: boolean;
  onLastEnded: () => void;
}) {
  const rowRef = useRef<HTMLLIElement>(null);
  const reload = useReloadSessions();
  const { mutateAsync, isPending, isSuccess } = useEndSession(session.id);
  const ending = isPending || isSuccess;
  const Icon = session.mobile ? Smartphone : Monitor;
  const device = session.device ?? "Aparelho não identificado";
  const used = session.current ? "Em uso agora" : lastUse(session.last_used_at);

  async function end() {
    if (ending) return;
    const key = `session-${session.id}`;
    try {
      await answered(key, mutateAsync());
      toast.success("Sessão encerrada.");
    } catch (failure) {
      const next = "confira em Aparelhos conectados: se ela ainda estiver lá, encerre de novo";
      if (saidDoubt(failure, key, `a sessão “${device}” foi encerrada`, next)) {
        return void reload();
      }
      if (!(failure instanceof ApiError) || failure.status !== 404) {
        if (failure instanceof Error) toast.error(failureText(failure));
        return;
      }
      toast("Esta sessão já tinha sido encerrada.");
    }
    const row = rowRef.current;
    if (row?.contains(document.activeElement)) {
      const next = row.nextElementSibling?.querySelector("button");
      if (next) next.focus();
      else onLastEnded();
    }
    await reload();
  }

  return (
    <li ref={rowRef} className="flex flex-col gap-3 py-3 md:flex-row md:items-center">
      <div className="flex min-w-0 flex-1 items-start gap-3">
        <Icon className="mt-0.5 size-5 shrink-0 text-muted-foreground" aria-hidden />
        <div className="min-w-0 space-y-1">
          <p className="wrap-anywhere">{device}</p>
          <p className="text-sm text-muted-foreground">{used}</p>
          {session.current && <Badge variant="secondary">Este aparelho</Badge>}
        </div>
      </div>
      {session.current && locked && (
        <Button variant="outline" className="h-11 w-full md:w-auto" disabled>
          <LogOut aria-hidden />
          Sair
        </Button>
      )}
      {session.current && !locked && <SignOutButton onSignOut={signOut} />}
      {!session.current && (
        <Button
          variant="outline"
          className={buttonClass}
          aria-label={ending ? undefined : `Encerrar sessão: ${device}, ${used.toLowerCase()}`}
          aria-disabled={ending}
          disabled={locked}
          onClick={end}
        >
          {ending ? "Encerrando…" : "Encerrar"}
        </Button>
      )}
    </li>
  );
}

function SessionsSkeleton() {
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-3">
        <span className="sr-only">Carregando sessões…</span>
        {Array.from({ length: 3 }, (_, index) => (
          <Skeleton key={index} className="h-28 w-full md:h-16" />
        ))}
      </div>
    </Delayed>
  );
}
