import { useEffect, useState } from "react";
import { replaceDocument, termsPath, useCurrentUser } from "@/lib/session";
import { noticeOnScreen } from "./lasting-notice";

// Everything else asks the API for something that it refuses until the person accepts.
export const opensBeforeTerms = (pathname: string) =>
  [
    "/novos-termos",
    "/novos-termos/pedidos",
    "/novos-termos/sair",
    "/configuracoes/seguranca",
    "/configuracoes/seguranca/atividade",
  ].includes(pathname);

export function openTerms() {
  const path = termsPath(window.location.pathname + window.location.search);
  const notice = noticeOnScreen();
  if (notice) replaceDocument(path, notice);
  else replaceDocument(path);
}

// With new terms not accepted, the API leaves the accounts out of the person: look here before saying that there is none.
// With `onlyOnOpening`, a page that was already open stays: the person may have typed something in it.
export function useNewTermsFirst(asked = true, onlyOnOpening = false) {
  const { data: user } = useCurrentUser();
  const mustAccept = Boolean(user?.pending_terms?.outdated && !user.workspace);
  const [stays, setStays] = useState(false);
  if (onlyOnOpening && asked && user && !mustAccept && !stays) setStays(true);
  const leaving = asked && mustAccept && !stays;
  useEffect(() => {
    if (leaving) openTerms();
  }, [leaving]);
  return leaving;
}
