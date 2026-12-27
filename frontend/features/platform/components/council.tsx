import { ExternalLink } from "lucide-react";
import { Button } from "@/components/ui/button";
import { brandName } from "@/lib/brand";
import { councilPages } from "./council-pages";

export function Council({ title, state }: { title: string; state: string }) {
  const pages = councilPages[state];
  return (
    <section className="space-y-3 text-sm">
      <h2 className="text-lg font-semibold">{title}</h2>
      {pages ? (
        <>
          <p>Procure pelo número na consulta do conselho e compare nome, tipo e situação.</p>
          <div className="flex flex-col gap-2 md:flex-row">
            <CouncilLink href={pages.search}>Abrir a consulta do CRECI-{state}</CouncilLink>
            {pages.certificate && <CouncilLink href={pages.certificate}>Abrir a certidão de regularidade</CouncilLink>}
          </div>
          <p>
            Se a página do conselho pedir para provar que você é uma pessoa, responda lá. O {brandName} não consulta o conselho por
            você.
          </p>
        </>
      ) : (
        <p>
          Ainda não temos o endereço da consulta do CRECI-{state}. Entre pelo site oficial do conselho, nunca por um link enviado
          pelo corretor.
        </p>
      )}
      <p>Não copie para cá nada além do que a decisão pede.</p>
    </section>
  );
}

function CouncilLink({ href, children }: { href: string; children: React.ReactNode }) {
  return (
    <Button asChild variant="outline" className="h-auto min-h-11 whitespace-normal">
      <a href={href} target="_blank" rel="noopener noreferrer">
        <span>
          {children}{" "}
          <span className="sr-only">(abre em nova aba)</span>
        </span>
        <ExternalLink aria-hidden />
      </a>
    </Button>
  );
}
