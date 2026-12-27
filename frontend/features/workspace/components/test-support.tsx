import { QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";

type User = components["schemas"]["CurrentUserDto"];

export const fail = (status: number, field: string | null = null, message = "Erro", code = "error", retryAfter = 0) =>
  HttpResponse.json(
    { error: { code, message, field } },
    { status, headers: retryAfter ? { "Retry-After": String(retryAfter) } : {} },
  );

export const signedIn = (workspace: User["workspace"] = null, workspaces?: User["workspaces"], pending_terms?: User["pending_terms"]) =>
  http.get("*/api/me", () =>
    HttpResponse.json({
      data: {
        id: "ana",
        name: "Ana Exemplo",
        email: "ana@exemplo.com",
        phone: "+5511912345678",
        agency_creation_enabled: false,
        properties_enabled: false,
        developments_enabled: false,
        development_units_enabled: false,
        rental_months_enabled: false,
        rental_fees_enabled: false,
        contract_templates_enabled: false,
        workspace,
        workspaces,
        pending_terms,
      },
    }),
  );

export const signedOut = () => http.get("*/api/me", () => fail(401));

export function renderPage(page: React.ReactNode, searchParams = "", client = createQueryClient()) {
  return render(
    <QueryClientProvider client={client}>
      <NuqsTestingAdapter searchParams={searchParams} hasMemory>
        {page}
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}
