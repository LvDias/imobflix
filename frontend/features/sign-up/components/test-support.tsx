import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import type { ChannelStatus, SignUp } from "../api/use-sign-up";

export const urls = {
  signUps: "*/api/sign-ups",
  current: "*/api/sign-ups/current",
  phone: "*/api/sign-ups/current/phone",
  codes: "*/api/sign-ups/current/:channel/codes",
  confirm: "*/api/sign-ups/current/:channel/confirm",
  terms: "*/api/terms",
  me: "*/api/me",
  refresh: "*/api/sessions/refresh",
};

const sent = (address: string): ChannelStatus => ({
  state: "code_sent",
  address,
  code_expires_at: new Date(Date.now() + 600_000).toISOString(),
  resend_available_at: new Date(Date.now() + 60_000).toISOString(),
  resend_block: null,
});

export function signUp(changes: { email?: Partial<ChannelStatus>; phone?: Partial<ChannelStatus>; completed?: boolean } = {}): SignUp {
  return {
    email: { ...sent("ana@exemplo.com"), ...changes.email },
    phone: { ...sent("+5511912345678"), ...changes.phone },
    completed: changes.completed ?? false,
  };
}

export const ok = (data: SignUp, status = 200) => HttpResponse.json({ data }, { status });

export const fail = (status: number, code = "error", field: string | null = null, message = "Erro", retryAfter?: number) =>
  HttpResponse.json(
    { error: { code, message, field } },
    { status, headers: retryAfter ? { "Retry-After": String(retryAfter) } : {} },
  );

export const signedOut = () => [http.get(urls.me, () => fail(401)), http.post(urls.refresh, () => fail(401))];

export const signedIn = () =>
  http.get(urls.me, () =>
    HttpResponse.json({
      data: { id: "1", name: "Ana Exemplo", email: "ana@exemplo.com", phone: "+5511912345678", workspace: null },
    }),
  );

export function renderPage(page: React.ReactNode) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(<QueryClientProvider client={client}>{page}</QueryClientProvider>);
}
