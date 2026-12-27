"use client";

import Link from "next/link";
import { RecordRows, RowGroup, useRows } from "@/components/shared/record-rows";
import { RecordSection } from "@/components/shared/record-section";
import { Button } from "@/components/ui/button";
import { useUndoLook, type MySite } from "./api";
import { TemplateDrawing } from "./template-drawing";
import { noticeTexts, sayUnreadable } from "./words";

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
  const notices = site.look_notices.map(({ kind }) => ({ kind, ...noticeTexts[kind] }));
  return (
    <RecordSection id="modelo" title="Modelo" summary={site.look_name}>
      <div className="flex flex-wrap items-start gap-4">
        <TemplateDrawing look={site.look} accent={site.accent} className="w-32" />
        <div className="min-w-0 flex-[1_1_14rem] space-y-3">
          <p className="font-semibold">{site.look_name}</p>
          {site.is_look_unreadable && <p className="text-sm">{sayUnreadable(site.look_name)}</p>}
          {notices.length > 0 && (
            <ul className="space-y-2 text-sm">
              {notices.map(({ kind, text, link }) => (
                <li key={kind}>
                  {text}{" "}
                  {link && (
                    <Link href={link.href} className="inline-flex min-h-11 items-center underline md:min-h-0">
                      {link.label}
                    </Link>
                  )}
                </li>
              ))}
            </ul>
          )}
          <div className="flex flex-wrap gap-3">
            <Button asChild variant="outline" className="h-11 md:h-9">
              <Link href="/meu-site/modelos">Trocar modelo</Link>
            </Button>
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
