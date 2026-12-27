import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { server } from "@/test/server";
import { broker, list, refuse, renderSignedIn } from "../../shared/test-support";
import type { Development, FloorPlan } from "../api/use-developments";
import { inventado, twoBedrooms } from "../test-support";
import { DevelopmentPage } from "./development-page";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), back: vi.fn(), push: vi.fn() }) }));

const store: FloorPlan = {
  ...twoBedrooms,
  id: "0193e0a0-0000-7000-8000-0000000000a2",
  name: "Loja",
  category: "store",
  availability: "unavailable",
  bedrooms: null,
  suites: null,
  price: null,
};
const at = `*/api/developments/${inventado.id}`;
let saved: Development;
let sent: { path: string; body: unknown }[];

const record = async (request: Request) => {
  const { pathname } = new URL(request.url);
  sent.push({ path: `${request.method} ${pathname.split(inventado.id)[1]}`, body: await request.json() });
};

function open(development: Partial<Development> = {}, permissions = broker) {
  saved = { ...inventado, floor_plans: [twoBedrooms, store], ...development };
  return renderSignedIn(
    <>
      <DevelopmentPage id={inventado.id} />
      <Toaster />
    </>,
    permissions,
    true,
    true,
  );
}
const section = () => screen.findByRole("region", { name: "Plantas e preços" });
const button = async (name: string) => within(await section()).findByRole("button", { name });
// "Mais ações" of the plan is closed at first.
async function action(verb: string, plan: string) {
  const more = await button(`Mais ações ${plan}`);
  if (more.getAttribute("aria-expanded") === "false") await userEvent.click(more);
  return button(`${verb} ${plan}`);
}

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  sent = [];
  server.use(
    http.get("*/api/developments/places", () => HttpResponse.json({ data: [] })),
    http.get("*/api/developers", () => list([])),
    http.get(at, () => HttpResponse.json({ data: saved })),
    http.get(`${at}/photos`, () => HttpResponse.json({ data: [], meta: { version: 1 } })),
    http.get(`${at}/history`, () => list([])),
  );
});

it("shows each floor plan with its price, its availability and the day of the check", async () => {
  open({}, ["property:read"]);
  const [first, second] = within(await section()).getAllByRole("listitem");
  for (const text of [
    "65 m² · 2 quartos · 1 vaga",
    "R$ 596.000,00",
    "Entrada R$ 60.000,00 · Parcela R$ 2.500,00 por mês",
    "Disponível",
    "Conferido em 20/12/2026",
  ]) {
    expect(within(first).getByText(text)).toBeInTheDocument();
  }
  expect(within(second).getByText("Preço não informado")).toBeInTheDocument();
  expect(within(second).getByText("Indisponível")).toBeInTheDocument();
  const buttons = within(await section()).getAllByRole("button");
  expect(buttons.map((each) => each.textContent)).toEqual([`Simular parcelas ${twoBedrooms.name}`]);
});

it("offers to send each floor plan, but the unavailable one, and gives the notices once", async () => {
  const send = {
    Plan: ({ plan }: { plan: FloorPlan }) => <button type="button">Enviar {plan.name}</button>,
    Notices: ({ development }: { development: Development }) => <p>Avisos de {development.name}</p>,
  };
  const few: FloorPlan = { ...twoBedrooms, id: "poucas", name: "Poucas", availability: "few_units" };
  const show = (plans: FloorPlan[]) => {
    saved = { ...inventado, floor_plans: plans };
    return renderSignedIn(<DevelopmentPage id={inventado.id} send={send} />, ["property:read"], true, true);
  };
  const { unmount } = show([twoBedrooms, few, store]);
  const buttons = within(await section()).getAllByRole("button");
  expect(buttons.map((each) => each.textContent)).toEqual([
    `Enviar ${twoBedrooms.name}`,
    `Simular parcelas ${twoBedrooms.name}`,
    "Enviar Poucas",
    "Simular parcelas Poucas",
  ]);
  expect(screen.getAllByText(`Avisos de ${inventado.name}`)).toHaveLength(1);
  unmount();

  show([store]);
  expect(await screen.findByRole("heading", { name: "Loja" })).toBeInTheDocument();
  expect(within(await section()).queryByRole("button")).not.toBeInTheDocument();
  expect(screen.queryByText(`Avisos de ${inventado.name}`)).not.toBeInTheDocument();
});

it("adds a floor plan with the fields of its category only, and goes to it", async () => {
  server.use(
    http.post(`${at}/floor-plans`, async ({ request }) => {
      await record(request);
      const plan = { ...twoBedrooms, name: "Sala comercial" };
      saved = { ...saved, missing: [], floor_plans: [plan] };
      return HttpResponse.json({ data: plan }, { status: 201 });
    }),
  );
  open({ floor_plans: [], missing: ["floor_plans"] });
  expect(await screen.findByText("Nenhuma planta ainda.")).toBeInTheDocument();
  const missing = screen.getByRole("region", { name: "Falta preencher" });
  await userEvent.click(within(missing).getByRole("button", { name: "Falta 1 dado" }));
  await userEvent.click(within(missing).getByRole("button", { name: "Plantas" }));
  const dialog = await screen.findByRole("dialog", { name: "Adicionar planta" });
  await userEvent.type(within(dialog).getByLabelText("Quartos"), "2");
  await userEvent.selectOptions(within(dialog).getByLabelText("Categoria"), "Sala");
  expect(within(dialog).queryByLabelText("Quartos")).not.toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  expect(await within(dialog).findByText("Informe o nome da planta.")).toBeInTheDocument();
  await userEvent.type(within(dialog).getByLabelText("Nome da planta"), "Sala comercial");
  await userEvent.type(within(dialog).getByLabelText("Área privativa (m²)"), "40,5");
  await userEvent.click(within(dialog).getByRole("radio", { name: "Poucas unidades" }));
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(dialog).not.toBeInTheDocument());
  expect(screen.getByRole("heading", { level: 3, name: "Sala comercial" })).toHaveFocus();
  expect(sent).toEqual([
    {
      path: "POST /floor-plans",
      body: {
        action_id: expect.any(String),
        floor_plan: {
          name: "Sala comercial",
          category: "office",
          availability: "few_units",
          private_area: "40.5",
          total_area: null,
          bathrooms: null,
          private_bathroom: null,
          rooms: null,
          floors: null,
          parking_spaces: null,
        },
      },
    },
  ]);
});

it("keeps the sheet open with the refusal of a repeated name", async () => {
  server.use(
    http.put(`${at}/floor-plans/${store.id}`, () => refuse(422, "Já existe uma planta com este nome.", "name", "validation_error")),
  );
  open();
  await userEvent.click(await action("Editar", "Loja"));
  const dialog = await screen.findByRole("dialog", { name: "Editar planta" });
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  expect(await within(dialog).findByText("Já existe uma planta com este nome.")).toBeInTheDocument();
  await waitFor(() => expect(within(dialog).getByLabelText("Nome da planta")).toHaveFocus());
});

it("notes the check of today at once, and says when somebody else saved first", async () => {
  let answers = 0;
  server.use(
    http.put(`${at}/floor-plans/${twoBedrooms.id}/availability`, async ({ request }) => {
      await record(request);
      answers += 1;
      if (answers === 2) return refuse(409, "Conflito", null, "conflict");
      const plan = { ...twoBedrooms, version: 6, checked_on: "2026-12-25" };
      saved = { ...saved, floor_plans: [plan, store] };
      return HttpResponse.json({ data: plan });
    }),
  );
  open();
  const check = await action("Conferi agora", twoBedrooms.name);
  await userEvent.click(check);
  expect(await screen.findByText("Conferência de hoje anotada.")).toBeInTheDocument();
  expect(await screen.findByText("Conferido em 25/12/2026")).toBeInTheDocument();
  expect(check).toHaveFocus();
  await userEvent.click(check);
  await waitFor(() => expect(sent).toHaveLength(2));
  expect(sent.map(({ body }) => body)).toEqual([
    { version: 5, availability: "available" },
    { version: 6, availability: "available" },
  ]);
  expect(await screen.findByText(/não foi salva/i)).toBeInTheDocument();
});

// The first may reach the server after its answer was given up, and be what refuses the second.
it.each([
  ["check", "put", "/availability", "Conferi agora", /^Não deu para confirmar se a conferência da planta “.+” foi anotada\./],
  ["removal", "delete", "", "Remover", /^Não deu para confirmar se a planta “.+” foi removida\./],
] as const)("says that a %s may have been done after a lost answer, also when the next is refused", async (kind, method, path, name, doubt) => {
  let answers = 0;
  server.use(
    http[method](`${at}/floor-plans/${twoBedrooms.id}${path}`, () => {
      answers += 1;
      return answers === 1 ? HttpResponse.error() : refuse(409, "Conflito", null, "conflict");
    }),
  );
  open();
  for (const times of [1, 2]) {
    await userEvent.click(await action(name, twoBedrooms.name));
    if (kind === "removal") {
      await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover" }));
    }
    await waitFor(() => expect(answers).toBe(times));
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    await waitFor(async () => expect(await action(name, twoBedrooms.name)).toHaveAttribute("aria-disabled", "false"));
  }
  expect(screen.queryByText(/não foi salva|Não foi possível/)).not.toBeInTheDocument();
});

it("removes for good, and goes to the next one", async () => {
  server.use(
    http.delete(`${at}/floor-plans/${twoBedrooms.id}`, ({ request }) => {
      expect(new URL(request.url).searchParams.get("version")).toBe("5");
      saved = { ...saved, floor_plans: [store] };
      return new HttpResponse(null, { status: 204 });
    }),
  );
  open();
  await userEvent.click(await action("Remover", twoBedrooms.name));
  const question = await screen.findByRole("alertdialog", { name: `Remover a planta ${twoBedrooms.name}?` });
  expect(question).toHaveTextContent("Não é possível restaurar.");
  await userEvent.click(within(question).getByRole("button", { name: "Remover" }));
  expect(await screen.findByText("Planta removida.")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { level: 3, name: "Loja" }).closest("li")).toHaveFocus());
  expect(screen.queryByRole("heading", { level: 3, name: twoBedrooms.name })).not.toBeInTheDocument();
});

it("goes to the heading after the last one, also when somebody else had removed it", async () => {
  server.use(
    http.delete(`${at}/floor-plans/${store.id}`, () => {
      saved = { ...saved, floor_plans: [] };
      return refuse(404, "Não encontrado", null, "not_found");
    }),
  );
  open({ floor_plans: [store] });
  await userEvent.click(await action("Remover", "Loja"));
  const question = await screen.findByRole("alertdialog", { name: "Remover a planta Loja?" });
  await userEvent.click(within(question).getByRole("button", { name: "Remover" }));
  expect(await screen.findByText("Não encontramos este registro. Ele pode já ter sido removido ou ter saído da sua lista.")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Plantas e preços" })).toHaveFocus());
});

it("reads a floor plan again after a conflict, and says when it is not there any more", async () => {
  server.use(http.put(`${at}/floor-plans/${store.id}`, () => refuse(409, "Conflito", null, "conflict")));
  open();
  await userEvent.click(await action("Editar", "Loja"));
  const dialog = await screen.findByRole("dialog", { name: "Editar planta" });
  const saveAndReload = async () => {
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await userEvent.click(await within(dialog).findByRole("button", { name: "Recarregar" }));
  };
  saved = { ...saved, floor_plans: [twoBedrooms, { ...store, name: "Loja térrea", version: 8 }] };
  await saveAndReload();
  await waitFor(() => expect(within(dialog).getByLabelText("Nome da planta")).toHaveValue("Loja térrea"));
  await userEvent.type(within(dialog).getByLabelText("Nome da planta"), " A");
  saved = { ...saved, floor_plans: [twoBedrooms] };
  await saveAndReload();
  expect(
    await within(dialog).findByText("Esta planta não existe mais. O que você digitou não foi salvo."),
  ).toBeInTheDocument();
  expect(within(dialog).queryByRole("button", { name: "Recarregar" })).not.toBeInTheDocument();
  expect(within(dialog).getByLabelText("Nome da planta")).toHaveValue("Loja térrea A");
});

it("shows the limit that the API says, and adds another one only when something changed after a lost answer", async () => {
  const limit = "Este empreendimento já tem o máximo de plantas.";
  server.use(
    http.post(`${at}/floor-plans`, async ({ request }) => {
      await record(request);
      return sent.length < 3 ? refuse(500) : refuse(409, limit, null, "refused");
    }),
  );
  open();
  await userEvent.click(await button("Adicionar planta"));
  const dialog = await screen.findByRole("dialog", { name: "Adicionar planta" });
  const save = () => userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  await userEvent.type(within(dialog).getByLabelText("Nome da planta"), "Cobertura");
  for (const count of [1, 2]) {
    await save();
    await waitFor(() => expect(sent).toHaveLength(count));
    await within(dialog).findByRole("alert");
  }
  await userEvent.type(within(dialog).getByLabelText("Quartos"), "3");
  await save();
  expect(await within(dialog).findByText(limit)).toBeInTheDocument();
  const ids = sent.map(({ body }) => (body as { action_id: string }).action_id);
  expect(ids[1]).toBe(ids[0]);
  expect(ids[2]).not.toBe(ids[0]);
});

it("does not offer to remove to who did not register the development", async () => {
  open({ can_manage: false });
  await action("Editar", "Loja");
  expect(screen.queryByRole("button", { name: "Remover Loja" })).not.toBeInTheDocument();
});

it("keeps in sight only what a floor plan asks for, and the rest behind one button", async () => {
  open({ price_list: { id: "janeiro", starts_on: "2027-01-01", ends_on: null, state: "in_force", can_remove: false, saved_at: "2026-12-28T15:00:00Z" } });
  const [, second] = within(await section()).getAllByRole("listitem");
  const names = () => within(second).getAllByRole("button").map((each) => each.textContent);
  expect(names()).toEqual(["Informar preço Loja", "Mais ações Loja"]);
  expect(within(second).getByText("Conferido em 20/12/2026")).toBeInTheDocument();
  const more = within(second).getByRole("button", { name: "Mais ações Loja" });
  await userEvent.click(more);
  expect(names().slice(2)).toEqual(["Conferi agora Loja", "Editar Loja", expect.stringMatching(/^Imagens \(\d+\) Loja$/), "Remover Loja"]);
  await userEvent.click(within(second).getByRole("button", { name: "Editar Loja" }));
  await userEvent.click(within(await screen.findByRole("dialog", { name: "Editar planta" })).getByRole("button", { name: "Cancelar" }));
  await waitFor(() => expect(within(second).getByRole("button", { name: "Editar Loja" })).toHaveFocus());
  await userEvent.click(more);
  expect(names()).toHaveLength(2);
});
