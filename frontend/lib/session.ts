import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import { confirmPerson, leavePage, suspendedAccount } from "@/lib/api/send";
import type { components } from "@/lib/api/schema";

export const currentUserKey = ["current-user"];
// The request that ends a membership: TermsWatch lets the person read its answer.
export const startDepartureKey = ["start-departure"];

export const signInNotices = {
  "sessao-encerrada": "Sua sessão terminou. Entre de novo.",
  "sessoes-encerradas": "Todas as sessões foram encerradas.",
  "senha-alterada": "Senha alterada. Entre com a nova senha.",
  "entre-de-novo": "Entre de novo para continuar.",
};

export function useCurrentUser() {
  return useQuery({
    queryKey: currentUserKey,
    // PersonWatch does it, with a read that starts after the person came back.
    refetchOnWindowFocus: false,
    queryFn: async ({ signal, client }) => {
      const { data, error, response } = await api.GET("/api/me");
      signal.throwIfAborted();
      if (!data) throw new ApiError(response, error);
      confirmPerson(data.data);
      const { pending_terms } = data.data;
      const before = client.getQueryData<typeof data.data>(currentUserKey);
      // The API still names it as the active one, but refuses all its routes: here nobody has it, and nothing asks for it.
      const suspended = suspendedAccount(data.data);
      if (suspended) return { ...data.data, workspace: null, suspended };
      // The account was not lost, only left out: what is on the screen, and typed in it, stays until TermsWatch decides.
      const person = pending_terms?.outdated && before?.workspace ? { ...before, pending_terms } : data.data;
      return { ...person, suspended: undefined };
    },
  });
}

// For who was invited only to create an account of their own: nothing there speaks of joining another one.
export const ownAccountPath = "/criar-conta?convite=conta";

export function useAccountEntry(enabled: boolean) {
  return useQuery({
    queryKey: ["account-entry"],
    enabled,
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/opened-invitation");
      if (data?.data.kind === "own_account") {
        // It did what it was for: kept, it would come back at each sign-in. If this fails, the person goes on all the same.
        await api.DELETE("/api/opened-invitation").catch(() => {});
        return ownAccountPath;
      }
      if (data) return "/convite";
      if (response.status === 404) return "/criar-conta";
      // Already accepted: the person has an account, which the page did not know of yet.
      if (response.status === 409) return "/";
      throw new ApiError(response, error);
    },
  });
}

export async function switchAccount(workspaceId: string, path = "/") {
  const { data, error, response } = await api.PUT("/api/active-workspace", { body: { workspace_id: workspaceId } });
  if (!data) throw new ApiError(response, error);
  leavePage(path);
}

export async function signOut() {
  const { error, response } = await api.POST("/api/sign-out");
  if (!response.ok) throw new ApiError(response, error);
  try {
    sessionStorage.removeItem(lostAccountKey);
  } catch {}
}

export type ArrivalNotice = string | { warning: string } | { text: string; link: { label: string; href: string } };

const arrivalNoticeKey = "arrival-notice";
const lostAccountKey = "lost-account";

export function replaceDocument(path: string, arrivalNotice?: ArrivalNotice) {
  try {
    if (arrivalNotice) sessionStorage.setItem(arrivalNoticeKey, JSON.stringify(arrivalNotice));
  } catch {}
  window.location.replace(path);
}

export function keepLostAccount(personId: string, name: string) {
  try {
    sessionStorage.setItem(lostAccountKey, JSON.stringify({ personId, name }));
  } catch {}
}

export function takeLostAccount(personId: string): string | null {
  try {
    const lost = JSON.parse(sessionStorage.getItem(lostAccountKey) ?? "null");
    sessionStorage.removeItem(lostAccountKey);
    return lost?.personId === personId ? lost.name : null;
  } catch {
    return null;
  }
}

export function takeArrivalNotice(): ArrivalNotice | null {
  try {
    const notice = sessionStorage.getItem(arrivalNoticeKey);
    sessionStorage.removeItem(arrivalNoticeKey);
    return notice && JSON.parse(notice);
  } catch {
    return null;
  }
}

export function signInPath({ notice, returnTo = "/" }: { notice?: keyof typeof signInNotices; returnTo?: string }) {
  const params = new URLSearchParams();
  if (notice) params.set("aviso", notice);
  if (returnTo !== "/") params.set("voltar", returnTo);
  return params.size > 0 ? `/entrar?${params}` : "/entrar";
}

export const termsPath = (returnTo = "/") =>
  returnTo === "/" ? "/novos-termos" : `/novos-termos?${new URLSearchParams({ voltar: returnTo })}`;

export function returnPath(search: string) {
  const path = new URLSearchParams(search).get("voltar") ?? "";
  return /^\/(?![/\\])[^\t\n\r]*$/.test(path) ? path : "/";
}

// The kind comes only in the list of accounts.
export const isInAgency = ({ workspace, workspaces = [] }: components["schemas"]["CurrentUserDto"]) =>
  workspaces.some(({ id, kind }) => id === workspace?.id && kind === "agency");
