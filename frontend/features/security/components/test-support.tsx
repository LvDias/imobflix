import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { MarketingConsent } from "../api/use-marketing-consent";
import type { Session } from "../api/use-sessions";
import type { TwoFactor } from "../api/use-two-factor";
import { SecurityPage } from "./security-page";

export const ana = {
  id: "ana",
  name: "Ana Exemplo",
  email: "ana@exemplo.com",
  phone: "+5511912345678",
  workspace: null,
};
const current: Session = {
  id: "s1",
  device: "Chrome no Windows",
  mobile: false,
  current: true,
  last_used_at: new Date().toISOString(),
};
export const phone: Session = { ...current, id: "s2", device: "Safari no iPhone", mobile: true, current: false };
const unknown: Session = { ...phone, id: "s3", device: null, last_used_at: "2026-01-05T15:00:00Z" };

export const ok = (data: unknown) => HttpResponse.json({ data });
export const fail = (
  status: number,
  code = "error",
  field: string | null = null,
  message = "Erro",
  retryAfter = 0,
) =>
  HttpResponse.json(
    { error: { code, message, field } },
    { status, headers: retryAfter ? { "Retry-After": String(retryAfter) } : {} },
  );
export const wrongPassword = () => fail(422, "validation_error", "current_password", "Senha incorreta.");

export function mockSecurity() {
  const state: { sessions: Session[]; twoFactor: TwoFactor; marketing: MarketingConsent } = {
    sessions: [current, phone, unknown],
    twoFactor: { enabled: false, recovery_codes_left: 0 },
    marketing: { granted: false, version: null, granted_at: null },
  };
  const handlers = [
    http.get("*/api/me", () => ok(ana)),
    http.get("*/api/me/data-copy", () => ok({ available_at: null })),
    http.get("*/api/two-factor", () => ok(state.twoFactor)),
    http.get("*/api/marketing-consent", () => ok(state.marketing)),
    http.get("*/api/sessions", ({ request }) =>
      HttpResponse.json({
        data: state.sessions,
        meta: {
          page: Number(new URL(request.url).searchParams.get("page")),
          per_page: 20,
          total: state.sessions.length,
        },
      }),
    ),
  ];
  return { state, handlers };
}

export function renderPage() {
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  return render(
    <QueryClientProvider client={client}>
      <NuqsTestingAdapter hasMemory>
        <SecurityPage />
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}

export const button = (name: string | RegExp) => screen.findByRole("button", { name });
export const click = async (name: string | RegExp) => userEvent.click(await button(name));
export const type = (label: string, text: string) => userEvent.type(screen.getByLabelText(label), text);
