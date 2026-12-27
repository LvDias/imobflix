import { api, ApiError } from "@/lib/api/client";
import { replaceDocument, signInPath } from "@/lib/session";

// The area never answers 401, which is what renews a session: this request does. It says nothing of the person to the page,
// so that no request of the area carries an account.
export async function renewSession() {
  const { error, response } = await api.GET("/api/me", { signal: AbortSignal.timeout(10_000) });
  if (response.status === 401) {
    const returnTo = window.location.pathname + window.location.search;
    replaceDocument(signInPath({ notice: "sessao-encerrada", returnTo }));
  }
  if (!response.ok) throw new ApiError(response, error);
}
