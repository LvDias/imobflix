"use client";

import Link from "next/link";
import { useRef } from "react";
import { RecordRows, RowGroup, useRows } from "@/components/shared/record-rows";
import { RecordSection } from "@/components/shared/record-section";
import { shownElement } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { useUndoLook, type MySite } from "./api";
import { TemplateDrawing } from "./template-drawing";
import { UseTemplate } from "./use-template";
import { editTemplate, noticeTexts, olderVersion, saveAsTemplate, sayUnreadable } from "./words";

// The row of the properties in "Meu site": the focus opens it, also when the person is already there.
const listingsRow = "imoveis-no-site";
const linkClass = "inline-flex min-h-11 items-center underline md:min-h-0";

// The row "Modelo" of "Meu site", like the others of that page. Outside it, it is a list of one.
export function TemplateRow({ site }: { site: MySite }) {
  const row = <Row site={site} />;
  if (useRows()) return row;
  return (
    <RecordRows placesButton>
      <RowGroup>{row}</RowGroup>
    </RecordRows>
  );
}

function Row({ site }: { site: MySite }) {
  const undo = useUndoLook();
  const nameRef = useRef<HTMLParagraphElement>(null);
  const templateId = site.look.from.template_id;
  const isDeleted = site.own_template_state === "deleted";
  const notices = site.look_notices.map(({ kind, code }) => {
    const { text, textOf, link } = noticeTexts[kind];
    return { kind, code, text: (code && textOf?.(code)) || text, isPhoto: Boolean(textOf), link };
  });
  return (
    <RecordSection id="modelo" title="Modelo" summary={site.look_name}>
      <div className="flex flex-wrap items-start gap-4">
        <TemplateDrawing look={site.look} accent={site.accent} className="w-32" />
        <div className="min-w-0 flex-[1_1_14rem] space-y-3">
          <p ref={nameRef} tabIndex={-1} className="font-semibold wrap-anywhere">
            {site.look_name}
          </p>
          {templateId && site.own_template_state === "changed" && (
            <>
              <p className="text-sm">{olderVersion}</p>
              <div className="flex flex-wrap gap-3">
                <UseTemplate choice={{ template_id: templateId }} headingRef={nameRef} />
              </div>
            </>
          )}
          {site.is_look_unreadable && <p className="text-sm">{sayUnreadable(site.look_name)}</p>}
          {notices.length > 0 && (
            <ul className="space-y-2 text-sm">
              {notices.map(({ kind, code, text, isPhoto, link }) => (
                <li key={kind}>
                  {text}{" "}
                  {link && (
                    <Link href={link.href} className={linkClass}>
                      {link.label}
                    </Link>
                  )}
                  {isPhoto && (
                    <span className="flex flex-wrap gap-x-4">
                      {templateId && (
                        <Link href={isDeleted ? saveAsTemplate : editTemplate(templateId)} className={linkClass}>
                          Escolher outra{" "}
                          <span className="sr-only">
                            {kind === "opening_photo_left" ? "imagem da abertura" : "imagem da página Contato"}
                          </span>
                        </Link>
                      )}
                      {code && (
                        <Link href={`/meu-site#${listingsRow}`} className={linkClass} onClick={() => shownElement(`#${listingsRow}`)?.focus()}>
                          Ver imóveis
                        </Link>
                      )}
                    </span>
                  )}
                </li>
              ))}
            </ul>
          )}
          <div className="flex flex-wrap gap-3">
            <Button asChild variant="outline" className="h-11 md:h-9">
              <Link href="/meu-site/modelos">Trocar modelo</Link>
            </Button>
            {isDeleted && (
              <Button asChild variant="outline" className="h-11 md:h-9">
                <Link href={saveAsTemplate}>Salvar como modelo</Link>
              </Button>
            )}
            {site.has_previous_look && (
              <Button
                variant="ghost"
                className="h-11 aria-disabled:opacity-50 md:h-9"
                aria-disabled={undo.isPending}
                onClick={() => {
                  if (!undo.isPending) undo.mutate(site.version);
                }}
              >
                Voltar ao anterior
              </Button>
            )}
          </div>
        </div>
      </div>
    </RecordSection>
  );
}
