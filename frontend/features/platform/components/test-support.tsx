import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { CheckRow, CreciCase } from "../api/use-checks";
import type { Entry } from "./area-context";
import { PlatformArea } from "./platform-area";

export const inHours = (hours: number) => new Date(Date.now() + hours * 3_600_000).toISOString();
export const entered = (): Entry => ({ has_two_factor: true, entered_until: inHours(4) });
export const closed: Entry = { has_two_factor: true, entered_until: null };

export const fail = (status: number, code = "error", field: string | null = null, message = "Erro", retryAfter = 0) =>
  HttpResponse.json(
    { error: { code, message, field } },
    { status, headers: retryAfter ? { "Retry-After": String(retryAfter) } : {} },
  );
export const notOfTheTeam = () => fail(404, "not_found");
export const entryEnded = () => fail(403, "platform_entry_required");

export const ana: CreciCase = {
  user_id: "0193e0a0-0000-7000-8000-0000000000a1",
  version: 7,
  is_own: false,
  state: "waiting",
  full_name: "Ana Exemplo",
  professional_name: "Ana Corretora Exemplo",
  document: { type: "cpf", ending: "12" },
  creci_number: "00000",
  creci_state: "GO",
  creci_type: "individual",
  has_photo: false,
  next_check_on: "2027-06-25",
  same_number: false,
  was_refused_or_suspended: false,
  same_document_refused: false,
  can_be_suspended: false,
  is_card_opened: false,
  asked_at: "2026-12-26T17:05:00Z",
  history: [{ event: "asked", creci_number: "00000", creci_state: "GO", occurred_at: "2026-12-26T17:05:00Z" }],
};

export const rowOf = (values: Partial<CheckRow> = {}): CheckRow => ({
  user_id: ana.user_id,
  is_own: false,
  state: "waiting",
  full_name: ana.full_name,
  creci_number: ana.creci_number,
  creci_state: ana.creci_state,
  creci_type: ana.creci_type,
  asked_at: ana.asked_at,
  ...values,
});

export const readsEntry = (answer: () => Response | Promise<Response>) => http.get("*/api/platform/entry", answer);
export const opensArea = () => readsEntry(() => HttpResponse.json({ data: entered() }));
export const signedIn = () =>
  http.get("*/api/me", () => HttpResponse.json({ data: { id: "bruno", name: "Bruno Exemplo", workspace: null, workspaces: [] } }));

export function renderArea(
  page: React.ReactNode,
  { search = "", onAddress = () => {} }: { search?: string; onAddress?: (query: string) => void } = {},
) {
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  render(
    <QueryClientProvider client={client}>
      <NuqsTestingAdapter searchParams={search} hasMemory onUrlUpdate={({ queryString }) => onAddress(queryString)}>
        <PlatformArea>{page}</PlatformArea>
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
  return client;
}

export const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));

export async function enter() {
  await userEvent.type(await screen.findByLabelText("Senha"), "senhalonga1!");
  await userEvent.type(screen.getByLabelText("Código do aplicativo"), "123 456");
  await press("Entrar na área");
}
