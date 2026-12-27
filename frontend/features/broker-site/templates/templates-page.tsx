"use client";

import { useQuery } from "@tanstack/react-query";
import { CircleCheck } from "lucide-react";
import Link from "next/link";
import { useEffect, useRef } from "react";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { retryAdvice } from "@/components/shared/failure-text";
import { PageHeader } from "@/components/shared/page-header";
import { Skeleton } from "@/components/ui/skeleton";
import { mySiteQuery, templatesQuery, type MySite, type ReadyLook, type Template } from "./api";
import { TemplateDrawing } from "./template-drawing";
import { previewOf, sayDrawing, sayUnreadable } from "./words";

const grid = "grid grid-cols-2 gap-x-4 gap-y-6 large-text:grid-cols-1 lg:grid-cols-4";

// The preview is another page, and gives the focus back to where the person was.
let lastSeen: ReadyLook | undefined;

function Thumbnail({ template, site }: { template: Template; site: MySite }) {
  const { ready } = template.look.from;
  const isInUse = site.look.from.ready === ready;
  const link = useRef<HTMLAnchorElement>(null);
  useEffect(() => {
    if (lastSeen !== ready) return;
    link.current?.focus();
    // Not at once: in development React shows the page twice, and the title would keep the focus.
    const id = setTimeout(() => {
      lastSeen = undefined;
    });
    return () => clearTimeout(id);
  }, [ready]);
  return (
    <li>
      <Link
        ref={link}
        href={previewOf(ready)}
        prefetch={false}
        aria-current={isInUse || undefined}
        onClick={() => {
          lastSeen = ready;
        }}
        className="group block rounded-md outline-offset-4"
      >
        <TemplateDrawing
          look={template.look}
          accent={site.accent}
          className="group-hover:border-foreground group-aria-[current=true]:border-foreground group-aria-[current=true]:ring-1 group-aria-[current=true]:ring-foreground"
        />
        <span className="mt-2 block font-semibold">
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
    </li>
  );
}

export function TemplatesPage() {
  const site = useQuery(mySiteQuery);
  const templates = useQuery(templatesQuery);
  const failed = [site, templates].filter(({ data, isError }) => isError && !data);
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
        <section aria-labelledby="modelos-prontos" className="max-w-4xl space-y-4">
          <h2 id="modelos-prontos" className="text-lg font-semibold">
            Prontos
          </h2>
          {site.data?.is_look_unreadable && <p className="text-sm">{sayUnreadable(site.data.look_name)}</p>}
          {site.data && templates.data ? (
            <ul className={grid}>
              {templates.data.map((template) => (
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
      )}
    </div>
  );
}
