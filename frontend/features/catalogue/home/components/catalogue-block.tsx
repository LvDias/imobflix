"use client";

import Link from "next/link";
import { useRef } from "react";
import { HomeBlock, NoticeWait } from "@/components/shared/home-block";
import type { components } from "@/lib/api/schema";
import { useCatalogueAccess, useCatalogueNotices } from "../../shared/api/use-catalogue";
import { CatalogueWatch } from "../../shared/components/catalogue-watch";

const maxLines = 5;
const requests = "/imoveis/catalogo/pedidos";

function lineOf({ kind, code, professional_name, request_id }: components["schemas"]["CatalogueNoticeDto"]) {
  return kind === "asked"
    ? { href: `${requests}#pedido-${request_id}`, text: `${professional_name} pediu o endereço do imóvel ${code}.` }
    : {
        href: `${requests}?ver=enviados&situacao=liberados#pedido-${request_id}`,
        text: `Endereço liberado: imóvel ${code}, de ${professional_name}.`,
      };
}

// Only with something new: loading and failing say nothing.
export function CatalogueBlock() {
  const { canSee, canWrite } = useCatalogueAccess();
  if (!canSee || !canWrite) return null;
  return (
    <>
      <CatalogueWatch />
      <Notices />
    </>
  );
}

function Notices() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useCatalogueNotices(true);
  if (!query.data) return <NoticeWait query={query} />;
  const { lines, offers_to_confirm: toConfirm } = query.data;
  const back = toConfirm === 1 ? "1 imóvel seu espera" : `${toConfirm} imóveis seus esperam`;
  const all = [
    ...(toConfirm > 0 ? [{ href: "/imoveis/catalogo/meus", text: `${back} a sua confirmação para voltar ao catálogo.` }] : []),
    ...lines.map(lineOf),
  ].slice(0, maxLines);
  if (all.length === 0) return null;
  return (
    <HomeBlock title="Catálogo" count={all.length} showsCount={false} empty="" query={query} headingRef={headingRef}>
      <ul className="divide-y">
        {all.map(({ href, text }) => (
          <li key={href}>
            <Link href={href} className="flex min-h-11 items-center py-2 text-sm text-primary underline">
              <span className="min-w-0 wrap-anywhere">{text}</span>
            </Link>
          </li>
        ))}
      </ul>
    </HomeBlock>
  );
}
