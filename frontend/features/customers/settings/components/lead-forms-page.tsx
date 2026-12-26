"use client";

import { CircleCheck, CircleOff, Globe, Plus, TriangleAlert } from "lucide-react";
import { useEffect, useEffectEvent, useId, useRef, useState } from "react";
import { toast } from "sonner";
import { readSoon } from "@/components/shared/as-asked";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { focusNext, useLandingAfterRow } from "@/components/shared/focus-next";
import { FormSheet, isUnconfirmed } from "@/components/shared/form-sheet";
import { dropDoubt, leavesWithAccess, sayDoubt } from "@/components/shared/lasting-notice";
import { StatusBadge, type Status } from "@/components/shared/status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadMore } from "@/features/customers/shared/components/load-more";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { isGone } from "@/features/customers/shared/components/is-gone";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { useLeadForms, useLeadFormWrites, type LeadForm, type ListedLeadForm } from "../api/use-lead-forms";
import { intentLabels } from "../schemas/lead-form";
import { AddNotice } from "./add-notice";
import { changedElsewhere } from "./changed-elsewhere";
import { LeadFormCode } from "./lead-form-code";
import { LeadFormEditor } from "./lead-form-editor";
import { PageFrame } from "./page-frame";

const active: Status = { label: "Ativo", icon: CircleCheck, tone: "success" };
const inactive: Status = { label: "Desligado", icon: CircleOff, tone: "muted" };

const createdNotice = "Formulário criado. Agora copie o código e cole no seu site.";
const changedNotice =
  "O código do site mudou. Copie e cole de novo. Enquanto isso, o formulário antigo continua funcionando.";
const changedWhileOffNotice =
  "O código do site mudou. Copie e cole de novo. O formulário está desligado: ligue para voltar a receber.";
const intentNotices = {
  buy: "A partir de agora, quem enviar entra como quem quer comprar, mesmo pelo código antigo. Copie e cole o novo agora.",
  sell: "A partir de agora, quem enviar entra como quem quer vender, mesmo pelo código antigo. Copie e cole o novo agora.",
};
const intentWhileOffNotices = {
  buy: "O formulário está desligado. Quando você ligar, quem enviar entra como quem quer comprar, mesmo pelo código antigo. Copie e cole o novo antes de ligar.",
  sell: "O formulário está desligado. Quando você ligar, quem enviar entra como quem quer vender, mesmo pelo código antigo. Copie e cole o novo antes de ligar.",
};
const missingForm = "Não encontramos este formulário na lista atual.";
const newKeyNotice = "A chave foi trocada e o código antigo parou de funcionar. Copie e cole o novo no seu site.";
// Read after a lost answer: someone else may have done it.
const changedKeyNotice = "A chave deste formulário mudou. Cole o código novo no seu site: o antigo parou de funcionar.";

type CodeView = { kind: "code"; form: LeadForm; notice?: string };
type View = { kind: "editor"; form?: LeadForm; reloads: number } | CodeView;

function noticeAfter(before: LeadForm | undefined, saved: LeadForm) {
  if (!before) return createdNotice;
  if (before.intent !== saved.intent) return (saved.is_active ? intentNotices : intentWhileOffNotices)[saved.intent];
  return saved.is_active ? changedNotice : changedWhileOffNotice;
}

// What the open code says after the form changed under it. With another key, the old code no longer works.
function noticeOver({ form, notice }: CodeView, saved: LeadForm) {
  if (notice === changedKeyNotice) return notice;
  if (notice === newKeyNotice || form.key !== saved.key) return newKeyNotice;
  const isSameCode = form.intent === saved.intent && form.consent_version === saved.consent_version;
  return isSameCode ? notice : noticeAfter(form, saved);
}

function titleOf(view: View) {
  if (view.kind === "code") return `Código de ${view.form.name}`;
  return view.form ? "Editar formulário" : "Novo formulário";
}

export function LeadFormsPage() {
  return (
    <PageFrame
      title="Formulários do site"
      description="Cole um formulário no seu site. Quem preencher vira um cartão em Novo."
      permission="workspace:write"
    >
      <LeadForms />
    </PageFrame>
  );
}

function LeadForms() {
  const query = useLeadForms();
  const { data, isFetching, isFetchNextPageError, isLoadingError, isPending, isRefetchError, refetch } = query;
  const { reload } = useLeadFormWrites();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const { sheet, show } = useSheet(headingRef);
  const [view, setView] = useState<View>({ kind: "editor", reloads: 0 });
  const shown = useRef<View>(undefined);

  function change(next: View) {
    shown.current = next;
    setView(next);
  }

  function open(button: HTMLElement, next: View) {
    change(next);
    show(button);
  }

  function onOpenChange(next: boolean) {
    if (!next) shown.current = undefined;
    sheet.onOpenChange(next);
  }

  function showCode(button: HTMLElement | null, form: LeadForm, notice?: string) {
    const confirming = document.querySelector("[role=alertdialog][data-state=open]");
    if (button && !shown.current && !confirming) open(button, { kind: "code", form, notice });
    else if (notice) {
      leavesWithAccess(
        toast.warning(
          `A chave de ${form.name} foi trocada e o código antigo parou de funcionar. Abra "Ver código" e cole o novo no seu site.`,
          { duration: Infinity, action: { label: "Entendi", onClick: () => {} } },
        ),
      );
    }
  }

  function onSaved(saved: LeadForm) {
    const before = view.form;
    if (before && before.intent === saved.intent && before.consent_version === saved.consent_version) {
      toast.success("Formulário salvo.");
      if (shown.current === view) onOpenChange(false);
      return;
    }
    showNewCode(saved, noticeAfter(before, saved));
  }

  function showNewCode(saved: LeadForm, notice?: string) {
    if (shown.current === view) change({ kind: "code", form: saved, notice });
    else if (notice) toast.success(notice, { duration: 10_000 });
  }

  function showNoticeAdded(button: HTMLElement | null, saved: LeadForm) {
    const notice = noticeAfter(saved, saved);
    const confirming = document.querySelector("[role=alertdialog][data-state=open]");
    if (button && !shown.current && !confirming) open(button, { kind: "code", form: saved, notice });
    else toast.success(notice, { duration: 10_000 });
  }

  async function reloadCode(open: CodeView) {
    try {
      const form = await reload(open.form.id);
      toast.error(form ? changedElsewhere : missingForm);
      if (shown.current !== open) return;
      if (form) change({ ...open, form, notice: noticeOver(open, form) });
      else onOpenChange(false);
    } catch (error) {
      if (error instanceof Error) toast.error(failureText(error));
    }
  }

  async function onReload() {
    const form = view.form && (await reload(view.form.id));
    if (shown.current !== view) return;
    if (view.form && !form) {
      onOpenChange(false);
      toast.error(missingForm);
      return;
    }
    change({ kind: "editor", form, reloads: view.kind === "editor" ? view.reloads + 1 : 0 });
  }

  const newForm = (
    <Button
      className="h-11 md:h-9"
      onClick={(event) => open(event.currentTarget, { kind: "editor", reloads: 0 })}
    >
      <Plus aria-hidden />
      Novo formulário
    </Button>
  );

  return (
    <section aria-labelledby="formularios" className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 id="formularios" ref={headingRef} tabIndex={-1} className="text-base font-semibold">
          Seus formulários
        </h2>
        {data && data.rows.length > 0 && newForm}
      </div>
      {isPending && <LoadingRows rows={2} />}
      {isLoadingError && (
        <ErrorState
          description="Não foi possível carregar seus formulários."
          retrying={isFetching}
          onRetry={() => {
            headingRef.current?.focus();
            void refetch();
          }}
        />
      )}
      {isRefetchError && !isFetchNextPageError && (
        <LoadFailure retrying={isFetching} onRetry={() => void refetch()}>
          Não foi possível atualizar.
        </LoadFailure>
      )}
      {data?.rows.length === 0 && (
        <EmptyState
          icon={Globe}
          title="Nenhum formulário ainda"
          description="Crie o primeiro e cole o código no seu site."
          action={newForm}
        />
      )}
      {data && data.rows.length > 0 && (
        <>
          <ul ref={listRef} className="space-y-4">
            {data.rows.map((form) => (
              <LeadFormCard
                key={form.id}
                form={form}
                headingRef={headingRef}
                onEdit={(button) => open(button, { kind: "editor", form, reloads: 0 })}
                onShowCode={showCode}
                onNoticeAdded={showNoticeAdded}
              />
            ))}
          </ul>
          <LoadMore query={query} listRef={listRef}>
            Carregar mais
          </LoadMore>
        </>
      )}
      <FormSheet title={titleOf(view)} {...sheet} onOpenChange={onOpenChange}>
        {view.kind === "code" ? (
          <LeadFormCode
            form={view.form}
            notice={view.notice}
            onNoticeAdded={(saved) => showNewCode(saved, noticeOver(view, saved))}
            onGone={() => reloadCode(view)}
          />
        ) : (
          <LeadFormEditor key={`${view.form?.id} ${view.reloads}`} leadForm={view.form} onSaved={onSaved} onReload={onReload} />
        )}
      </FormSheet>
    </section>
  );
}

function LeadFormCard({
  form,
  headingRef,
  onEdit,
  onShowCode,
  onNoticeAdded,
}: {
  form: ListedLeadForm;
  headingRef: React.RefObject<HTMLElement | null>;
  onEdit: (button: HTMLElement) => void;
  onShowCode: (button: HTMLElement | null, form: LeadForm, notice?: string) => void;
  onNoticeAdded: (button: HTMLElement | null, saved: LeadForm) => void;
}) {
  const { name, intent, sites, is_active } = form;
  const id = useId();
  const rowRef = useRef<HTMLLIElement>(null);
  const switchRef = useRef<HTMLButtonElement>(null);
  const turned = useRef(false);
  const codeRef = useRef<HTMLButtonElement>(null);
  const keyRef = useRef<HTMLButtonElement>(null);
  const dialogClosed = useRef(() => {});
  const [busy, setBusy] = useState(false);
  const moreRef = useRef<HTMLButtonElement>(null);
  const moreId = useId();
  const [showsMore, setShowsMore] = useState(false);
  const { update, replaceKey, reload } = useLeadFormWrites();
  useLandingAfterRow(rowRef, headingRef);

  // "Desligar" may be inside of what is closed.
  const land = useEffectEvent(() => {
    if (turned.current) focusNext(null, is_active && !showsMore ? moreRef.current : switchRef.current);
    turned.current = false;
  });
  useEffect(() => land(), [is_active]);

  // `onLost`: nobody knows whether it was done. It gets the form as it is now, when that could be read.
  async function run(write: () => Promise<void>, onLost?: (error: Error, current?: ListedLeadForm) => Promise<void> | void) {
    if (busy) return;
    setBusy(true);
    try {
      await write();
    } catch (error) {
      const lost = onLost && error instanceof Error && isUnconfirmed(error) ? error : undefined;
      const current = lost || isGone(error) ? await readSoon(() => reload(form.id)).catch(() => undefined) : undefined;
      // Someone else may have turned it: then the switch is drawn again, and the effect gives it the focus back.
      if (!current || current.is_active === is_active) turned.current = false;
      if (lost) await onLost?.(lost, current);
      else if (isGone(error)) toast.error(changedElsewhere);
      else if (error instanceof Error) toast.error(failureText(error));
    } finally {
      setBusy(false);
    }
  }

  const turnKey = `turn-${form.id}`;
  const turn = (on: boolean) => {
    const done = () => {
      dropDoubt(turnKey);
      toast.success(on ? "Formulário ligado." : "Formulário desligado.");
    };
    return run(
      async () => {
        turned.current = true;
        await update(form, { is_active: on });
        done();
      },
      (error, current) => {
        if (current?.is_active === on) return done();
        const next = `confira a situação de ${name} em Formulários do site antes de repetir`;
        leavesWithAccess(sayDoubt(turnKey, maybeDone(error, on ? "o formulário foi ligado" : "o formulário foi desligado", next)));
      },
    );
  };

  const newKey = `key-${form.id}`;
  const showCode = (button: HTMLElement) =>
    run(async () => {
      const current = await reload(form.id);
      if (current) {
        dropDoubt(newKey);
        onShowCode(button, current);
      } else toast.error(missingForm);
    });

  const changeKey = () => {
    const closed = new Promise<void>((resolve) => (dialogClosed.current = resolve));
    const show = async (saved: LeadForm, notice: string) => {
      await closed;
      dropDoubt(newKey);
      onShowCode(keyRef.current, saved, notice);
    };
    return run(
      async () => show(await replaceKey(form), newKeyNotice),
      (_, current) => {
        if (current && current.key !== form.key) return show(current, changedKeyNotice);
        // Never by itself again: another try makes another key, and stops the one that was just pasted.
        const now = current
          ? "No momento, ela é a mesma. Confira em Ver código antes de repetir."
          : "Se foi, o código do seu site parou de funcionar. Abra Ver código e compare com o do site.";
        leavesWithAccess(sayDoubt(newKey, `Não deu para confirmar se a chave de ${name} foi trocada. ${now}`));
      },
    );
  };

  const hidden = <span className="sr-only">{name}</span>;
  const button = { variant: "outline", className: "h-11 aria-disabled:opacity-50 md:h-9", "aria-disabled": busy } as const;

  return (
    <li ref={rowRef} tabIndex={-1} aria-labelledby={id}>
      <Card className="gap-4 p-4 text-sm">
        <div className="space-y-1">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 id={id} className="min-w-0 text-base font-semibold wrap-anywhere">
              {name}
            </h3>
            <StatusBadge status={is_active ? active : inactive} />
          </div>
          <p>{intentLabels[intent]}</p>
          <ul aria-label="Endereços do site" className="text-muted-foreground">
            {sites.map((site) => (
              <li key={site} className="wrap-anywhere">
                {site}
              </li>
            ))}
          </ul>
        </div>
        {form.has_old_code && (
          <Alert role={undefined}>
            <TriangleAlert className="text-warning!" aria-hidden />
            <AlertDescription className="text-foreground">
              <p>
                Nos últimos 30 dias, podem ter chegado envios de um código antigo. Copie e cole o novo no seu site. O formulário
                continua recebendo.
              </p>
              <Button {...button} onClick={(event) => void showCode(event.currentTarget)}>
                Ver código {hidden}
              </Button>
            </AlertDescription>
          </Alert>
        )}
        {!form.is_notice_current && (
          <div>
            <AddNotice form={form} headingRef={headingRef} onAdded={(saved) => onNoticeAdded(codeRef.current, saved)} />
          </div>
        )}
        <div className="grid grid-cols-2 gap-2 md:flex large-text:grid-cols-1">
          <Button {...button} ref={codeRef} onClick={(event) => void showCode(event.currentTarget)}>
            Ver código {hidden}
          </Button>
          <Button {...button} aria-disabled={false} onClick={(event) => onEdit(event.currentTarget)}>
            Editar {hidden}
          </Button>
          {!is_active && (
            <Button {...button} ref={switchRef} onClick={() => void turn(true)}>
              Ligar {hidden}
            </Button>
          )}
          <Button
            {...button}
            ref={moreRef}
            aria-disabled={false}
            aria-expanded={showsMore}
            aria-controls={moreId}
            onClick={() => setShowsMore(!showsMore)}
          >
            Mais ações {hidden}
          </Button>
        </div>
        {/* Only hidden: the focus comes back to the button that opened a question or the code. */}
        <div id={moreId} hidden={!showsMore} className="grid grid-cols-2 gap-2 md:flex large-text:grid-cols-1">
          {is_active && (
            <ConfirmDialog
              trigger={
                <Button {...button} ref={switchRef}>
                  Desligar {hidden}
                </Button>
              }
              title="Desligar este formulário?"
              description="Quem tentar enviar verá uma mensagem de erro no seu site."
              confirmLabel="Desligar"
              onConfirm={() => void turn(false)}
              headingRef={headingRef}
            />
          )}
          <ConfirmDialog
            trigger={
              <Button {...button} ref={keyRef}>
                Trocar chave {hidden}
              </Button>
            }
            title="Trocar a chave deste formulário?"
            description="O código que está no site para de funcionar agora. Você precisará colar o novo."
            confirmLabel="Trocar chave"
            onConfirm={() => void changeKey()}
            onClosed={() => dialogClosed.current()}
            headingRef={headingRef}
          />
        </div>
      </Card>
    </li>
  );
}
