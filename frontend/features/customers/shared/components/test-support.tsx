import { File as NodeFile } from "node:buffer";
import { QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { onTestFinished, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { ApiError } from "@/lib/api/client";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import type { FoundContact } from "./contact-search";

export const ana = { id: "membro-ana", name: "Ana Exemplo" };
export const bia: FoundContact = {
  id: "bia",
  name: "Bia Inventada",
  whatsapp: "+5562999990000",
  profiles: ["buyer", "investor"],
};

export const member = (id: string, name: string, is_current_user = false) => ({
  id,
  name,
  email: null,
  role: "broker",
  finance_granted: false,
  is_current_user,
});

export function serveMembers(members = [member("membro-caio", "Caio Teste"), member("membro-ana","Ana Exemplo", true)]) {
  server.use(
    http.get("*/api/members", ({ request }) => {
      const params = new URL(request.url).searchParams;
      const page = Number(params.get("page"));
      const per_page = Number(params.get("per_page"));
      return HttpResponse.json({
        data: members.slice((page - 1) * per_page, page * per_page),
        meta: { page, per_page, total: members.length },
      });
    }),
  );
}

export function renderSignedIn(
  ui: React.ReactNode,
  permissions = ["customer:read", "customer:document"],
  kind: "individual" | "agency" = "individual",
  properties_enabled = false,
  developments_enabled = false,
  rental_months_enabled = false,
  visits_enabled?: boolean,
  proposals_enabled?: boolean,
  contract_templates_enabled = false,
  development_units_enabled = false,
  property_match_enabled?: boolean,
) {
  const client = createQueryClient();
  client.setDefaultOptions({ ...client.getDefaultOptions(), queries: { retry: false } });
  client.setQueryData(currentUserKey, {
    id: "pessoa-ana",
    name: "Ana Exemplo",
    email: "ana@exemplo.com",
    phone: "+5511912345678",
    properties_enabled,
    can_register_properties: properties_enabled && permissions.includes("property:write"),
    departures_enabled: true,
    developments_enabled,
    development_units_enabled,
    rental_months_enabled,
    rental_fees_enabled: false,
    visits_enabled,
    proposals_enabled,
    contract_templates_enabled,
    property_match_enabled,
    workspace: { id: "conta", role: "broker", permissions },
    workspaces: [{ id: "conta", name: "Conta Exemplo", role: "broker", kind }],
  });
  client.setQueryDefaults(currentUserKey, { staleTime: Infinity });
  const wrapper = ({ children }: { children: React.ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return { ...render(ui, { wrapper }), client };
}

export const refusal = (status: number, field: string | null = null, message = "Erro", retryAfter?: number) =>
  new ApiError(new Response(null, { status, headers: retryAfter ? { "Retry-After": String(retryAfter) } : {} }), {
    error: { code: "error", field, message },
  });

export function drawFramesEarly() {
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => process.nextTick(callback));
  onTestFinished(() => void vi.unstubAllGlobals());
}

// Vitest cannot send the bytes of a file of jsdom.
export async function sendFilesNatively() {
  const Native = (await new Response(new URLSearchParams("a=b")).formData()).constructor as typeof FormData;
  vi.stubGlobal(
    "FormData",
    class extends Native {
      set(name: string, value: string | Blob) {
        super.set(name, typeof value === "string" ? value : (new NodeFile(["%PDF"], "pedido.pdf") as unknown as File));
      }
    },
  );
  onTestFinished(() => void vi.unstubAllGlobals());
}
