"use client";

import { useQuery } from "@tanstack/react-query";
import { CircleCheck, LayoutTemplate, Plus } from "lucide-react";
import Link from "next/link";
import { createParser, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useRef, useState } from "react";
import { z } from "zod";
import { Delayed } from "@/components/shared/delayed";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { retryAdvice } from "@/components/shared/failure-text";
import { FormSheet } from "@/components/shared/form-sheet";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { keyOf, mySiteQuery, templatesQuery, type Choice, type MySite, type OwnTemplate, type Template } from "./api";
import { copyName } from "./draft";
import { DeleteTemplate, OwnTemplateActions } from "./own-template-actions";
import { TemplateDrawing } from "./template-drawing";
import { TemplateForm, type TemplateStart } from "./template-form";
import { UseTemplate } from "./use-template";
import { olderVersion, previewOf, sayDrawing, sayUnreadable } from "./words";

const grid = "grid grid-cols-2 gap-x-4 gap-y-6 large-text:grid-cols-1 lg:grid-cols-4";
const maxTemplates = 20;
const button = "h-11 md:h-9";

const parseAsId = createParser({
  parse: (value) => (z.guid().safeParse(value).success ? value : null),
  serialize: String,
});
// "do-site" makes one from what the site has.
const address = { novo: parseAsStringLiteral(["1", "do-site"]), editar: parseAsId, duplicar: parseAsId };
const closed = { novo: null, editar: null, duplicar: null };

const discardQuestion = {
  title: "Descartar o que você mudou?",
  description: "O que você mudou será perdido.",
  leaveLabel: "Descartar",
};

// The preview is another page, and gives the focus back to where the person was.
let lastSeen: string | undefined;

function Thumbnail({ template, site, children }: { template: Template | OwnTemplate; site: MySite; children?: React.ReactNode }) {
  const key = keyOf(template.look.from);
  const isInUse = keyOf(site.look.from) === key;
  const link = useRef<HTMLAnchorElement>(null);
  const { ready, template_id: id } = template.look.from;
  const choice: Choice | undefined = ready ? { ready } : id ? { template_id: id } : undefined;
  useEffect(() => {
    if (lastSeen !== key) return;
    link.current?.focus();
    // Not at once: in development React shows the page twice, and the title would keep the focus.
    const timer = setTimeout(() => {
      lastSeen = undefined;
    });
    return () => clearTimeout(timer);
  }, [key]);
  if (!choice) return null;
  return (
    <li className="min-w-0">
      <Link
        ref={link}
        href={previewOf(choice)}
        prefetch={false}
        aria-current={isInUse || undefined}
        onClick={() => {
          lastSeen = key;
        }}
        className="group block rounded-md outline-offset-4"
      >
        <TemplateDrawing
          look={template.look}
          accent={"accent" in template ? template.accent : site.accent}
          className="group-hover:border-foreground group-aria-[current=true]:border-foreground group-aria-[current=true]:ring-1 group-aria-[current=true]:ring-foreground"
        />
        <span className="mt-2 block font-semibold wrap-anywhere">
          {template.name}
          <span className="sr-only">{sayDrawing(template.look)}</span>
        </span>
        {isInUse && (
          <span className="flex items-center gap-1.5 text-sm">
            <CircleCheck className="size-4 shrink-0 text-success" aria-hidden />
            No seu site
          </span>
        )}
      </Link>
      {isInUse && site.own_template_state === "changed" && (
        <div className="mt-2 flex flex-wrap gap-2">
          <p className="text-sm">{olderVersion}</p>
          <UseTemplate choice={choice} headingRef={link} />
        </div>
      )}
      {children}
    </li>
  );
}

export function TemplatesPage({ siteClassName = "" }: { siteClassName?: string }) {
  const site = useQuery(mySiteQuery);
  const templates = useQuery(templatesQuery);
  const [{ novo, editar, duplicar }, setAddress] = useQueryStates(address);
  const ownRef = useRef<HTMLHeadingElement>(null);
  const opener = useRef<HTMLElement>(null);
  const failed = [site, templates].filter(({ data, isError }) => isError && !data);
  const own = templates.data?.own ?? [];
  const unreadable = templates.data?.unreadable ?? [];
  const isFull = own.length + unreadable.length >= maxTemplates;
  const asked = editar ?? duplicar;
  const found = own.find(({ id }) => id === asked);

  function startOf(mine: MySite, ready: Template[]): TemplateStart | undefined {
    if (found && (editar || !isFull)) {
      const { look, accent, name } = found;
      return editar
        ? { look, accent, name, editing: found, isGuided: false }
        : { look, accent, name: copyName(name), isGuided: false };
    }
    // The one that would be the next is refused only after everything was chosen.
    if (asked || isFull) return;
    if (novo === "do-site") return { look: mine.look, accent: mine.accent, name: "", isGuided: false };
    if (novo) return { look: ready[0].look, accent: mine.accent, name: "", isGuided: true };
  }
  // What is being changed stays, also when the list is read again without it or with a newer one.
  const wanted = asked ?? novo;
  const key = wanted && `${editar ? "edit" : "new"}-${wanted}`;
  const [kept, setKept] = useState<{ key: string; start: TemplateStart }>();
  if (kept && kept.key !== key) setKept(undefined);
  const next = site.data && templates.data && startOf(site.data, templates.data.ready);
  if (key && next && !kept) setKept({ key, start: next });
  const start = kept?.key === key ? kept?.start : undefined;
  const close = () => void setAddress(closed);
  const open = (next: { novo?: "1"; editar?: string; duplicar?: string }, from: HTMLElement) => {
    opener.current = from;
    void setAddress({ ...closed, ...next });
  };
  const create = (
    <Button className={button} onClick={(event) => open({ novo: "1" }, event.currentTarget)}>
      <Plus aria-hidden />
      Criar modelo
    </Button>
  );

  return (
    <div className="space-y-6">
      <PageHeader title="Modelos" description="Escolha como o seu site aparece. Seus textos e imóveis não mudam." />
      {failed.length > 0 ? (
        <ErrorState
          title="Não foi possível carregar os modelos."
          description={retryAdvice(failed[0].error)}
          retrying={failed.some(({ isFetching }) => isFetching)}
          onRetry={() => failed.forEach(({ refetch }) => void refetch())}
        />
      ) : (
        <>
          <section aria-labelledby="modelos-prontos" className="max-w-4xl space-y-4">
            <h2 id="modelos-prontos" className="text-lg font-semibold">
              Prontos
            </h2>
            {site.data?.is_look_unreadable && <p className="text-sm">{sayUnreadable(site.data.look_name)}</p>}
            {site.data && templates.data ? (
              <ul className={grid}>
                {templates.data.ready.map((template) => (
                  <Thumbnail key={template.look.from.ready} template={template} site={site.data} />
                ))}
              </ul>
            ) : (
              <Delayed>
                <div aria-busy="true" className={grid}>
                  <span className="sr-only">Carregando…</span>
                  {[0, 1, 2, 3].map((place) => (
                    <Skeleton key={place} className="aspect-9/16 w-full rounded-none" />
                  ))}
                </div>
              </Delayed>
            )}
          </section>
          {site.data && templates.data && (
            <section aria-labelledby="seus-modelos" className="max-w-4xl space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <h2 id="seus-modelos" ref={ownRef} tabIndex={-1} className="scroll-mt-24 text-lg font-semibold">
                  Seus modelos
                </h2>
                {own.length + unreadable.length > 0 && !isFull && create}
              </div>
              {asked && !found && <p role="status">Este modelo não está na sua lista. Ele pode ter sido apagado.</p>}
              {isFull && <p className="text-sm">Você já tem 20 modelos. Apague um para criar outro.</p>}
              {own.length + unreadable.length > 0 ? (
                <ul className={grid}>
                  {own.map((template) => (
                    <Thumbnail key={template.id} template={template} site={site.data}>
                      <OwnTemplateActions
                        template={template}
                        isInUse={site.data.look.from.template_id === template.id}
                        isFull={isFull}
                        headingRef={ownRef}
                        onEdit={(from) => open({ editar: template.id }, from)}
                        onDuplicate={(from) => open({ duplicar: template.id }, from)}
                      />
                    </Thumbnail>
                  ))}
                  {unreadable.map((template) => (
                    <li key={template.id} className="min-w-0 space-y-2">
                      <p className="font-semibold wrap-anywhere">{template.name}</p>
                      <p className="text-sm">Não deu para ler este modelo. Você só pode apagar.</p>
                      <DeleteTemplate
                        template={template}
                        isInUse={site.data.look.from.template_id === template.id}
                        headingRef={ownRef}
                      />
                    </li>
                  ))}
                </ul>
              ) : (
                <EmptyState
                  icon={LayoutTemplate}
                  title="Você ainda não criou um modelo."
                  description="Comece de um pronto e mude o que quiser."
                  action={create}
                />
              )}
            </section>
          )}
        </>
      )}
      <FormSheet
        title={start?.editing ? "Editar modelo" : novo === "do-site" ? "Salvar como modelo" : duplicar ? "Duplicar modelo" : "Criar modelo"}
        open={Boolean(start)}
        startsAtTitle
        roomy
        question={discardQuestion}
        onOpenChange={(isOpen) => {
          if (!isOpen) close();
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          const from = opener.current;
          (from?.isConnected ? from : ownRef.current)?.focus();
        }}
      >
        {start && templates.data && (
          <TemplateForm
            key={key}
            start={start}
            templates={templates.data}
            siteClassName={siteClassName}
            onClose={close}
          />
        )}
      </FormSheet>
    </div>
  );
}
