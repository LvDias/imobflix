"use client";

import Link from "next/link";
import { FileText } from "lucide-react";
import { toast } from "sonner";
import { formatDay } from "@/components/shared/business-date";
import { failureText } from "@/components/shared/failure-text";
import { dropDoubt, saidDoubt } from "@/components/shared/lasting-notice";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { termsPath, useCurrentUser } from "@/lib/session";
import { useDismissTermsNotice } from "../api/use-terms";

// Above everything on Início. Without a new version, nothing.
export function TermsNotice() {
  const { data: user } = useCurrentUser();
  const { mutate, isPending } = useDismissTermsNotice();
  const pending = user?.pending_terms;
  const notice = user?.terms_notice;
  if (!pending && !notice) return null;
  return (
    <Alert role={undefined} className="mb-6">
      <FileText aria-hidden />
      <AlertDescription className="text-foreground">
        {pending ? (
          <p>
            <strong className="font-semibold">
              Os Termos de uso e a Política de privacidade mudam em {formatDay(pending.effective_on)}.
            </strong>{" "}
            Leia o que mudou e aceite antes para continuar sem interrupção.
          </p>
        ) : (
          <p>
            <strong className="font-semibold">Atualizamos os Termos de uso e a Política de privacidade.</strong> Seus
            direitos não mudaram.
          </p>
        )}
        <div className="mt-2 flex flex-wrap gap-2">
          <Button asChild variant="outline" className="h-11 md:h-9">
            <Link href={termsPath()}>Ver o que mudou</Link>
          </Button>
          {notice && (
            <Button
              variant="ghost"
              className="h-11 aria-disabled:opacity-50 md:h-9"
              aria-disabled={isPending}
              onClick={() => {
                if (isPending) return;
                mutate(notice.version, {
                  onSuccess: () => {
                    dropDoubt("terms-notice");
                    document.querySelector("h1")?.focus();
                  },
                  onError: (error) => {
                    if (!saidDoubt(error, "terms-notice", "o aviso foi dispensado", "toque de novo em Entendi")) {
                      toast.error(failureText(error));
                    }
                  },
                });
              }}
            >
              Entendi
            </Button>
          )}
        </div>
      </AlertDescription>
    </Alert>
  );
}
