import { useEffect, useState } from "react";
import { replaceDocument, termsPath, useCurrentUser } from "@/lib/session";

// Everything else asks the API for something that it refuses until the person accepts.
export const opensBeforeTerms = (pathname: string) =>
  ["/novos-termos", "/configuracoes/seguranca", "/configuracoes/seguranca/atividade"].includes(pathname);

// With new terms not accepted, the API leaves the accounts out of the person: look here before saying that there is none.
// With `onlyOnOpening`, a page that was already open stays: the person may have typed something in it.
export function useNewTermsFirst(asked = true, onlyOnOpening = false) {
  const { data: user } = useCurrentUser();
  const mustAccept = Boolean(user?.pending_terms?.outdated && !user.workspace);
  const [stays, setStays] = useState(false);
  if (onlyOnOpening && asked && user && !mustAccept && !stays) setStays(true);
  const leaving = asked && mustAccept && !stays;
  useEffect(() => {
    if (leaving) replaceDocument(termsPath(window.location.pathname + window.location.search));
  }, [leaving]);
  return leaving;
}
