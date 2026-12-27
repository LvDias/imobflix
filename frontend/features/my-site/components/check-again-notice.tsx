"use client";

import { TriangleAlert } from "lucide-react";
import Link from "next/link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";

type Property = components["schemas"]["PropertyDto"];

const names = new Intl.ListFormat("pt-BR", { type: "disjunction" });

// The district, the city or the state changed: the site does not show it until somebody reads its texts again.
export function CheckAgainNotice({ property: { id, site } }: { property: Property }) {
  // The property goes on saying it after the account may not have a site any more.
  const hasSite = useCurrentUser().data?.site_enabled;
  if (!hasSite || !site || site.is_checked) return null;
  return (
    <Alert role="note">
      <TriangleAlert className="text-warning" aria-hidden />
      <AlertDescription className="space-y-3 text-foreground">
        <p>Este imóvel saiu do site, porque o bairro, a cidade ou o estado mudou. Ele volta quando os textos e as fotos forem conferidos.</p>
        {site.can_check ? (
          <Button asChild variant="outline" className="h-11 md:h-9">
            <Link href={`/meu-site?conferir=${id}`}>Conferir textos e fotos</Link>
          </Button>
        ) : (
          site.checkers.length > 0 && <p className="wrap-anywhere">Quem pode conferir: {names.format(site.checkers)}.</p>
        )}
      </AlertDescription>
    </Alert>
  );
}
