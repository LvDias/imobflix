import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { server } from "@/test/server";
import { broker, list, renderSignedIn } from "../../shared/test-support";
import { inventado } from "../test-support";
import { RemovedDevelopmentsPage } from "./removed-developments-page";

const { push } = vi.hoisted(() => ({ push: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ push, replace: vi.fn(), back: vi.fn() }) }));

it("restores a development, and leads to it", async () => {
  const { id, name } = inventado;
  let restored = false;
  server.use(
    http.get("*/api/developments/removed", () =>
      list(
        restored
          ? []
          : [
              {
                ...{ id, name, developer_name: "Construtora Exemplo", district: "Setor Bueno", city: "Goiânia" },
                ...{ removed_at: "2026-12-20T15:00:00Z", removed_by: { name: "Ana Exemplo" } },
              },
            ],
      ),
    ),
    http.post(`*/api/developments/${id}/restoration`, () => {
      restored = true;
      return HttpResponse.json({ data: inventado });
    }),
  );
  renderSignedIn(
    <NuqsTestingAdapter hasMemory>
      <RemovedDevelopmentsPage />
      <Toaster />
    </NuqsTestingAdapter>,
    broker,
    true,
    true,
  );
  expect(await screen.findByText("Construtora Exemplo · Setor Bueno, Goiânia")).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: `Restaurar ${name}` }));
  expect(await screen.findByText("Empreendimento restaurado.")).toBeInTheDocument();
  expect(await screen.findByText("Nenhum empreendimento removido")).toBeInTheDocument();
});
