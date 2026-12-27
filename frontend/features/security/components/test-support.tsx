import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, within } from "@testing-library/react";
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
    http.get("*/api/me/morning-email", () => ok({ enabled: false })),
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

export function testClient() {
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  return client;
}

export function renderPage({ searchParams = "", client = testClient() } = {}) {
  return render(
    <QueryClientProvider client={client}>
      <NuqsTestingAdapter hasMemory searchParams={searchParams}>
        <SecurityPage />
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}

export const button = (name: string | RegExp) => screen.findByRole("button", { name });
export const click = async (name: string | RegExp) => userEvent.click(await button(name));
export const type = (label: string, text: string) => userEvent.type(screen.getByLabelText(label), text);

export const rowTitles = [
  "E-mail e celular",
  "Senha",
  "Verificação em duas etapas",
  "Aparelhos conectados",
  "Baixar meus dados",
] as const;
export type RowTitle = (typeof rowTitles)[number];

// The button of a row comes before the ones inside it.
export async function rowButton(title: RowTitle) {
  const row = await screen.findByRole("region", { name: title });
  return within(row).getAllByRole("button")[0];
}

export async function openRow(title: RowTitle) {
  const toggle = await rowButton(title);
  if (toggle.getAttribute("aria-expanded") === "false") await userEvent.click(toggle);
}

export async function renderOpenPage() {
  const page = renderPage();
  for (const title of rowTitles) await openRow(title);
  return page;
}
