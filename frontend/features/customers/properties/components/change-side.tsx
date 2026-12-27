"use client";

import { ArrowLeftRight } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog, useWhenClosed } from "@/components/shared/confirm-dialog";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { focusNext } from "@/components/shared/focus-next";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { lastingNotice, openRecordNotice } from "@/components/shared/lasting-notice";
import { useRowNote } from "@/components/shared/record-rows";
import { shownElement } from "@/components/shared/shown-element";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { propertyOpenedBefore } from "@/features/customers/shared/components/opened-before";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import type { Property } from "../api/use-property";
import { useOpenSideRequest, useSideRequestWrites, type Side, type SideRequest } from "../api/use-side-requests";

type Listing = NonNullable<Property["listing"]>;
type Action = "ask" | "accept" | "refuse" | "cancel";

const noticeId = "pedido-de-lado";
const alertId = "aviso-do-pedido-de-lado";
const requestOver = "Este pedido não vale mais.";
const alreadyAsked = "Já existe um pedido aberto para este imóvel.";
const words: Record<Action, { button: string; busy: string; send: string; done: string }> = {
  ask: { button: "Pedir mudança", busy: "Enviando…", send: "Enviar pedido", done: "enviado" },
  accept: { button: "Aceitar", busy: "Aceitando…", send: "Aceitar pedido", done: "aceito" },
  refuse: { button: "Recusar", busy: "Recusando…", send: "Recusar pedido", done: "recusado" },
  cancel: { button: "Cancelar pedido", busy: "Cancelando…", send: "Cancelar pedido", done: "cancelado" },
};

const unsureOf = (action: Action) => `Não deu para confirmar se o pedido foi ${words[action].done}.`;

function textOf(error: Error, action: Action) {
  if (isUnconfirmed(error)) return `${unsureOf(action)} Confira em Captação antes de repetir.`;
  return error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused"
    ? "O imóvel mudou. Confira e tente de novo."
    : failureText(error);
}

const captorOf = ({ captor }: Listing) => captor?.name ?? "o captador";

// Said by who reads. The rule about who brought the people is always there: its presence tells nothing about this property,
// and the refusal of the API never says why.
// The titular has no departure.
function consequences(to: Side, listing: Listing, isOwner: boolean) {
  const name = captorOf(listing);
  const document = "Confira se a autorização assinada diz o mesmo. Esta mudança não muda o documento.";
  if (to === "agency") {
    const effect = listing.is_captor
      ? `A equipe passa a ver o imóvel, sem o proprietário e o endereço exato. Você continua como captador.${isOwner ? "" : " Se sair, o imóvel fica na imobiliária."}`
      : `A equipe passa a ver o imóvel. ${name} continua como captador. Se sair, o imóvel fica.`;
    return [effect, document];
  }
  const effect = listing.is_captor
    ? `O imóvel passa a ser seu${isOwner ? ", dentro desta imobiliária" : " e vai com você se sair"}. A equipe deixa de ver.`
    : `O imóvel passa a ser de ${name} e vai junto se sair da imobiliária. A equipe deixa de ver.`;
  const rule = `Só dá para passar o imóvel a ${name} se ${name} trouxe os proprietários, quem assinou a autorização e as pessoas das locações, também das que já terminaram.`;
  return [effect, rule, document];
}

// Under what "Captação" says, for the captor and for who manages the agency.
export function ChangeSide({
  property: { id, listing },
  headingRef,
}: {
  property: Property;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
}) {
  const workspace = useCurrentUser().data?.workspace;
  const permissions = workspace?.permissions ?? [];
  const isOwner = workspace?.role === "owner";
  const takesPart =
    Boolean(listing?.sees_everything && (listing.is_captor || permissions.includes("property:manage"))) &&
    permissions.includes("property:write");
  const query = useOpenSideRequest(id, takesPart);
  const writes = useSideRequestWrites(id);
  const router = useRouter();
  const [pending, setPending] = useState<Action>();
  const [failure, setFailure] = useState<string>();
  const closing = useWhenClosed();
  // The request whose question is open, or null for the question that asks for one: when that changes underneath, the
  // question goes away and the person is told.
  const [asked, setAsked] = useState<string | null>();
  const here = useRef(false);
  useEffect(() => {
    here.current = true;
    return () => {
      here.current = false;
    };
  }, []);

  const request = query.data;
  if (asked !== undefined && request !== undefined && (request?.id ?? null) !== asked) {
    setAsked(undefined);
    setFailure(asked ? requestOver : alreadyAsked);
  }
  useRowNote(takesPart && request && "Pedido aberto para mudar de quem é", true);
  useRowNote(failure, true);
  if (!listing || !takesPart) return null;
  if (query.isLoadingError) {
    // An API without these requests, or whose reader stopped seeing the property.
    if (query.error instanceof ApiError && [403, 404].includes(query.error.status)) return null;
    return (
      <LoadFailure
        retrying={query.isFetching}
        onRetry={() => {
          headingRef.current?.focus();
          void query.refetch();
        }}
      >
        Não foi possível ver se há um pedido para mudar de quem é o imóvel.
      </LoadFailure>
    );
  }
  if (request === undefined) return null;

  async function end(action: Action, write: () => Promise<unknown>) {
    const closed = closing.closed();
    setPending(action);
    setFailure(undefined);
    try {
      await write();
      toast.success(`Pedido ${words[action].done}.`);
      await writes.readAgain(action === "accept");
    } catch (error) {
      if (!(error instanceof Error)) return;
      const mayBeOver = error instanceof ApiError && [403, 404, 409].includes(error.status);
      if (mayBeOver || isUnconfirmed(error)) await writes.readAgain(true);
      await closed;
      if (isUnconfirmed(error) && writes.isGone()) {
        toast.error(`${unsureOf(action)} Seu acesso a este imóvel mudou.`, lastingNotice);
      } else if (here.current) setFailure(textOf(error, action));
      else {
        const late = isUnconfirmed(error)
          ? ""
          : `A resposta de “${words[action].send}” chegou depois que você saiu da página. `;
        toast.error(
          textOf(error, action),
          openRecordNotice(late + propertyOpenedBefore, () => router.push(`/imoveis/${id}`)),
        );
      }
    } finally {
      setPending(undefined);
    }
  }

  // When the button that had the focus goes away.
  const returnRef = {
    get current() {
      return shownElement(`#${alertId}`) ?? shownElement(`#${noticeId}`) ?? headingRef.current;
    },
  };
  const question = (action: Action, title: string, sentences: string[], write: () => Promise<unknown>) => (
    <ConfirmDialog
      trigger={
        <Button
          variant={action === "accept" ? "default" : "outline"}
          className="h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-fit"
          aria-disabled={Boolean(pending)}
          onClick={(event) => {
            if (pending) event.preventDefault();
          }}
        >
          {pending === action ? words[action].busy : words[action].button}{" "}
          {action === "ask" && <span className="sr-only">de quem é o imóvel</span>}
        </Button>
      }
      title={title}
      description={sentences.join("\n\n")}
      confirmLabel={words[action].send}
      cancelLabel={action === "cancel" ? "Voltar" : "Cancelar"}
      destructive={false}
      onConfirm={() => void end(action, write)}
      onClosed={closing.onClosed}
      onOpenChange={(open) => {
        setAsked(open ? (request?.id ?? null) : undefined);
        if (open) setFailure(undefined);
      }}
      headingRef={returnRef}
    />
  );

  const other: Side = listing.belongs_to === "agency" ? "captor" : "agency";
  const nameOf = (to: Side) => (to === "agency" ? "a imobiliária" : captorOf(listing));
  return (
    <>
      {failure && (
        <div key={failure} id={alertId} ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{failure}</FormAlert>
        </div>
      )}
      {request && (
        <RequestNotice key={request.id} request={request} listing={listing} isOwner={isOwner}>
          <LandWhenGone targetRef={returnRef} />
          {request.can_answer &&
            question(
              "accept",
              `Passar o imóvel para ${nameOf(request.belongs_to)}?`,
              [...consequences(request.belongs_to, listing, isOwner), "Para voltar atrás, só com outro pedido aceito."],
              () => writes.accept(request.id),
            )}
          {request.can_answer &&
            question(
              "refuse",
              "Recusar o pedido?",
              ["O imóvel continua como está. Outro pedido pode ser feito depois."],
              () => writes.refuse(request.id),
            )}
          {request.can_cancel &&
            question("cancel", "Cancelar o pedido?", ["O imóvel continua como está."], () => writes.cancel(request.id))}
        </RequestNotice>
      )}
      {/* Without a captor there is nobody to give it to. One that waits for a departure is not changed by anyone. */}
      {!request && listing.can_edit && (other === "agency" || listing.captor) && (
        <div key={`${other} ${listing.captor?.name}`}>
          <LandWhenGone targetRef={returnRef} />
          {question(
            "ask",
            `Pedir para passar o imóvel para ${nameOf(other)}?`,
            ["Nada muda até a outra parte aceitar. Se o pedido for aceito:", ...consequences(other, listing, isOwner)],
            () => writes.ask(other),
          )}
        </div>
      )}
    </>
  );
}

function LandWhenGone({ targetRef }: { targetRef: { readonly current: HTMLElement | null } }) {
  const land = useEffectEvent(() => focusNext(null, targetRef.current));
  useEffect(() => () => land(), []);
  return null;
}

function RequestNotice({
  request: { belongs_to, can_answer, created_at, requested_by },
  listing,
  isOwner,
  children,
}: {
  request: SideRequest;
  listing: Listing;
  isOwner: boolean;
  children: React.ReactNode;
}) {
  const day = formatDay(localDateTime(created_at).date);
  const administrators = isOwner ? "um administrador" : "outro administrador ou do titular";
  return (
    <Alert role="note">
      <ArrowLeftRight aria-hidden />
      <AlertDescription className="w-full max-w-none min-w-0 justify-items-stretch gap-3 text-foreground">
        <h3 id={noticeId} tabIndex={-1} className="font-semibold wrap-anywhere">
          Pedido para passar o imóvel para{" "}
          {belongs_to === "agency" ? "a imobiliária" : `${captorOf(listing)}, como captador`}
        </h3>
        <p className="wrap-anywhere">{requested_by ? `${requested_by.name} pediu em ${day}.` : `Pedido em ${day}.`}</p>
        <p className="wrap-anywhere">
          {/* The captor and who manages answer each other: the captor who cannot answer is who asked. */}
          {can_answer
            ? "Nada muda até você responder."
            : `Esperando a resposta de ${listing.is_captor ? administrators : captorOf(listing)}. Nada muda até lá.`}
        </p>
        <div className="flex flex-col gap-2 empty:hidden md:flex-row md:flex-wrap">{children}</div>
      </AlertDescription>
    </Alert>
  );
}
