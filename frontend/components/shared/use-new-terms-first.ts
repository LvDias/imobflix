import { useEffect } from "react";
import { replaceDocument, termsPath, useCurrentUser } from "@/lib/session";

// Everything else asks the API for something that it refuses until the person accepts.
export const opensBeforeTerms = (pathname: string) =>
  ["/novos-termos", "/configuracoes/seguranca", "/configuracoes/seguranca/atividade"].includes(pathname);

// With new terms not accepted, the API leaves the accounts out of the person: look here before saying that there is none.
export function useNewTermsFirst(asked = true) {
  const { data: user } = useCurrentUser();
  const leaving = Boolean(asked && user?.pending_terms?.outdated && !user.workspace);
  useEffect(() => {
    if (leaving) replaceDocument(termsPath(window.location.pathname + window.location.search));
  }, [leaving]);
  return leaving;
}
