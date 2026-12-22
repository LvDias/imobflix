import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { AppRouterContext, type AppRouterInstance } from "next/dist/shared/lib/app-router-context.shared-runtime";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { vi } from "vitest";
import { server } from "@/test/server";
import type { Profile } from "../api/use-profile";
import { ProfilePage } from "./profile-page";

export const profileUrl = "*/api/profile";

export const refuse = (status: number, field: string | null = null, message = "Erro") =>
  HttpResponse.json({ error: { code: "error", field, message } }, { status });

export function serve(profile: Profile) {
  const api = {
    profile,
    bodies: [] as { path: string; body: Record<string, unknown> }[],
    reveals: [] as string[],
  };
  server.use(
    http.get(profileUrl, () => HttpResponse.json({ data: api.profile })),
    http.put(`${profileUrl}/:step`, async ({ request, params }) => {
      api.bodies.push({ path: String(params.step), body: (await request.json()) as Record<string, unknown> });
      return HttpResponse.json({ data: api.profile });
    }),
    http.post(`${profileUrl}/reveals`, async ({ request }) => {
      const { field } = (await request.json()) as { field: string };
      api.reveals.push(field);
      const value = field === "creci_card" ? "https://bucket.exemplo.com/carteira" : "52998224725";
      return HttpResponse.json({ data: { value } });
    }),
  );
  return api;
}

export function renderPage(search = "") {
  window.history.replaceState(null, "", "/configuracoes/perfil");
  const push = vi.fn();
  const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
  const router = { push } as unknown as AppRouterInstance;
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const view = render(
    <AppRouterContext value={router}>
      <QueryClientProvider client={client}>
        <NuqsTestingAdapter searchParams={search} onUrlUpdate={onUrlUpdate} hasMemory>
          <ProfilePage />
        </NuqsTestingAdapter>
      </QueryClientProvider>
    </AppRouterContext>,
  );
  return { ...view, onUrlUpdate, push };
}

export const findStep = (name: RegExp) => screen.findByRole("heading", { level: 2, name });
export const save = () => userEvent.click(screen.getByRole("button", { name: /^Salvar e/ }));
