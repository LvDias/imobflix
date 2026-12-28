import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { toast } from "sonner";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { drawFramesEarly, renderSignedIn } from "@/features/customers/shared/components/test-support";
import { expectFailureAfterDiscarding, heldRequest } from "@/test/late-failure";
import { server } from "@/test/server";
import { FunnelPage } from "./funnel-page";

type Schemas = components["schemas"];

const everything = ["customer:read", "customer:write", "workspace:write"];
const stage = (id: string, name: string, kind: Schemas["StageKindDto"] = "open") => ({ id, name, kind });
const refuse = (status: number, code: string, message: string, field: string | null = null) =>
  HttpResponse.json({ error: { code, message, field } }, { status });

let stages: Schemas["StageDto"][];
let labels: Schemas["LabelUsageDto"][];

beforeEach(() => {
  vi.restoreAllMocks();
  window.location.hash = "";
  stages = [
    stage("novo", "Novo", "new"),
    stage("contato", "Em contato"),
    stage("visita", "Visita"),
    stage("papeis", "Papelada", "documentation"),
    stage("fechado", "Fechado", "closed"),
    stage("perdido", "Perdido", "lost"),
  ];
  labels = [
    { id: "vip", name: "VIP", color: "blue", contacts: 3, deals: 1 },
    { id: "revenda", name: "Revenda", color: "green", contacts: 0, deals: 0 },
  ];
  server.use(
    http.get("*/api/stages", () => HttpResponse.json({ data: stages })),
    http.get("*/api/labels", () => HttpResponse.json({ data: labels })),
    http.put("*/api/stages/order", async ({ request }) => {
      const { stage_ids } = (await request.json()) as Schemas["StageOrderBody"];
      const middle = stage_ids.map((id) => stages.find((stage) => stage.id === id)!);
      stages = [stages[0], ...middle, ...stages.slice(-2)];
      return HttpResponse.json({ data: stages });
    }),
    http.delete("*/api/stages/:id", ({ params }) => {
      const [data] = stages.filter(({ id }) => id === params.id);
      stages = stages.filter(({ id }) => id !== params.id);
      return HttpResponse.json({ data });
    }),
    http.delete("*/api/labels/:id", ({ params }) => {
      const [data] = labels.filter(({ id }) => id === params.id);
      labels = labels.filter(({ id }) => id !== params.id);
      return HttpResponse.json({ data });
    }),
  );
});

const section = (name: string) => within(screen.getByRole("region", { name }));
const stageNames = () =>
  section("Etapas")
    .getAllByRole("listitem")
    .map((row) => row.querySelector("p")?.textContent);
const button = (name: string) => screen.findByRole("button", { name });
const confirm = async (name: string) =>
  userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name }));

it("says that the name was lost when someone else removed the stage", async () => {
  renderSignedIn(<><FunnelPage /><Toaster /></>, everything);
  await userEvent.click(await button("Renomear Visita"));
  await userEvent.type(await screen.findByLabelText("Nome da etapa"), " marcada");
  server.use(
    http.put("*/api/stages/order", () => {
      stages = stages.filter(({ id }) => id !== "visita");
      return refuse(409, "conflict", "x");
    }),
  );
  await userEvent.click(await button("Descer Em contato"));
  expect(await screen.findByText("Esta etapa já foi removida. O que você digitou não foi salvo.")).toBeInTheDocument();
  expect(screen.queryByLabelText("Nome da etapa")).not.toBeInTheDocument();
});

it("says that the name was lost, in a notice that stays, when the stage changed elsewhere", async () => {
  const warning = vi.spyOn(toast, "warning");
  server.use(http.patch("*/api/stages/:id", () => refuse(409, "conflict", "x")));
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Renomear Visita"));
  await userEvent.type(await screen.findByLabelText("Nome da etapa"), " marcada{Enter}");
  await waitFor(() => expect(screen.queryByLabelText("Nome da etapa")).not.toBeInTheDocument());
  expect(warning).toHaveBeenCalledExactlyOnceWith(
    "Estes dados foram alterados em outro lugar. A lista já mostra a versão atual. O que você digitou não foi salvo.",
    expect.objectContaining({ duration: Infinity }),
  );
});

it("locks the fixed stages and the ends of the others", async () => {
  renderSignedIn(<FunnelPage />, everything);
  expect(await button("Subir Em contato")).toHaveAttribute("aria-disabled", "true");
  expect(await button("Descer Papelada")).toHaveAttribute("aria-disabled", "true");
  expect(screen.getAllByText("Etapa fixa")).toHaveLength(3);
  expect(screen.queryByRole("button", { name: /(Subir|Descer|Renomear|Remover) (Novo|Fechado|Perdido)/ })).toBeNull();
  expect(screen.getByText("A partir daqui, o cartão destaca o que falta para fechar.").closest("li")).toHaveTextContent("Papelada");
});

it("moves a stage, announces it and keeps the focus", async () => {
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Descer Em contato"));
  expect(await screen.findByText("Em contato, posição 3 de 6.")).toBeInTheDocument();
  expect(stageNames()).toEqual(["Novo", "Visita", "Em contato", "Papelada", "Fechado", "Perdido"]);
  expect(stages.map(({ id }) => id).slice(1, 3)).toEqual(["visita", "contato"]);
  expect(await button("Descer Em contato")).toHaveFocus();
});

it("sends quick moves in order", async () => {
  renderSignedIn(<FunnelPage />, everything);
  const down = await button("Descer Em contato");
  await userEvent.dblClick(down);
  await waitFor(() => expect(stages.map(({ id }) => id).slice(1, 4)).toEqual(["visita", "papeis", "contato"]));
  expect(stageNames()[3]).toBe("Em contato");
});

it("puts the stage back when the move fails", async () => {
  const error = vi.spyOn(toast, "error");
  server.use(http.put("*/api/stages/order", () => refuse(409, "conflict", "Conflito")));
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Subir Visita"));
  await waitFor(() =>
    expect(error).toHaveBeenCalledWith("Estes dados foram alterados em outro lugar. A lista já mostra a versão atual."),
  );
  expect(stageNames().slice(1, 3)).toEqual(["Em contato", "Visita"]);
});

it("announces nothing for a move that waited behind a refused one", async () => {
  const error = vi.spyOn(toast, "error");
  let orders = 0;
  server.use(
    http.put("*/api/stages/order", async () => {
      orders += 1;
      await new Promise((resolve) => setTimeout(resolve, 300));
      return refuse(409, "conflict", "Conflito");
    }),
  );
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.dblClick(await button("Descer Em contato"));
  await waitFor(() => expect(error).toHaveBeenCalledOnce());
  await waitFor(() => expect(stageNames().slice(1, 3)).toEqual(["Em contato", "Visita"]));
  await new Promise((resolve) => setTimeout(resolve, 300));
  expect(orders).toBe(1);
  expect(screen.queryByText(/posição/)).toBeNull();
});

it("moves a stage that was just added while the list still reloads", async () => {
  let slow = false;
  let orders: string[][] = [];
  server.use(
    http.get("*/api/stages", async () => {
      if (slow) await new Promise((resolve) => setTimeout(resolve, 400));
      return HttpResponse.json({ data: stages });
    }),
    http.post("*/api/stages", () => {
      const data = stage("nova", "Vistoria");
      stages = stages.toSpliced(-2, 0, data);
      slow = true;
      return HttpResponse.json({ data }, { status: 201 });
    }),
    http.put("*/api/stages/order", async ({ request }) => {
      orders = [...orders, ((await request.json()) as Schemas["StageOrderBody"]).stage_ids];
      return HttpResponse.json({ data: stages });
    }),
  );
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.type(await screen.findByRole("textbox", { name: "Nova etapa" }), "Vistoria{Enter}");
  await userEvent.click(await button("Subir Vistoria"));
  await waitFor(() => expect(orders).toEqual([["contato", "visita", "nova", "papeis"]]));
});

it("adds a stage before Fechado and shows a repeated name in the field", async () => {
  server.use(
    http.post("*/api/stages", async ({ request }) => {
      const { name = "" } = (await request.json()) as Schemas["StageBody"];
      if (name === "visita") return refuse(422, "validation_error", "Já existe uma etapa com este nome.", "name");
      const data = stage("nova", name);
      stages = stages.toSpliced(-2, 0, data);
      return HttpResponse.json({ data }, { status: 201 });
    }),
  );
  renderSignedIn(<FunnelPage />, everything);
  const field = await screen.findByRole("textbox", { name: "Nova etapa" });
  await userEvent.type(field, "{Enter}");
  expect(await screen.findByText("Dê um nome à etapa.")).toBeInTheDocument();
  await userEvent.type(field, "a".repeat(41));
  expect(await screen.findByText("Use até 40 caracteres.")).toBeInTheDocument();
  await userEvent.clear(field);
  await userEvent.type(field, "visita{Enter}");
  expect(await screen.findByText("Já existe uma etapa com este nome.")).toBeInTheDocument();
  await userEvent.clear(field);
  await userEvent.type(field, "Vistoria{Enter}");
  expect(await screen.findByText("Vistoria, posição 5 de 7.")).toBeInTheDocument();
  expect(stageNames().at(-3)).toBe("Vistoria");
  expect(field).toHaveValue("");
  expect(field).toHaveFocus();
});

it("renames a stage in its row and returns the focus", async () => {
  server.use(
    http.patch("*/api/stages/:id", async ({ params, request }) => {
      const { name = "" } = (await request.json()) as Schemas["StageBody"];
      stages = stages.map((stage) => (stage.id === params.id ? { ...stage, name } : stage));
      return HttpResponse.json({ data: stages.find(({ id }) => id === params.id) });
    }),
  );
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Renomear Visita"));
  const field = screen.getByRole("textbox", { name: "Nome da etapa" });
  await userEvent.clear(field);
  await userEvent.type(field, "Visita marcada{Enter}");
  await waitFor(async () => expect(await button("Renomear Visita marcada")).toHaveFocus());
});

it("returns the focus of a rename when a frame comes before the redraw", async () => {
  drawFramesEarly();
  server.use(http.patch("*/api/stages/:id", () => HttpResponse.json({ data: stages[2] })));
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Renomear Visita"));
  await userEvent.type(screen.getByRole("textbox", { name: "Nome da etapa" }), " nova{Enter}");
  await waitFor(async () => expect(await button("Renomear Visita")).toHaveFocus());
});

it("leaves the focus where the person went while the name was saved", async () => {
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback, 20));
  onTestFinished(() => void vi.unstubAllGlobals());
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  server.use(http.patch("*/api/stages/:id", () => held.then(() => HttpResponse.json({ data: stages[2] }))));
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Renomear Visita"));
  await userEvent.type(screen.getByRole("textbox", { name: "Nome da etapa" }), " nova{Enter}");
  const other = screen.getByRole("textbox", { name: "Nova etapa" });
  await userEvent.click(other);
  release();
  await button("Renomear Visita");
  await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
  expect(other).toHaveFocus();
});

it("removes a stage, and warns about the one of the documents", async () => {
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Remover Papelada"));
  expect(await screen.findByRole("alertdialog", { name: "Remover a etapa Papelada?" })).toHaveTextContent(
    "Ela sai do quadro. O destaque do que falta para fechar passará a aparecer em todas as etapas.",
  );
  await confirm("Remover etapa");
  await waitFor(() => expect(stageNames()).not.toContain("Papelada"));
  await waitFor(() => expect(section("Etapas").getByText("Fechado").closest("li")).toHaveFocus());
});

it("links to the deals of a stage that cannot be removed", async () => {
  const message = "Esta etapa tem 4 negócios. Mova-os para outra etapa antes de remover.";
  server.use(http.delete("*/api/stages/:id", () => refuse(409, "refused", message)));
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Remover Visita"));
  await confirm("Remover etapa");
  expect(await screen.findByRole("alert")).toHaveTextContent(message);
  expect(screen.getByRole("link", { name: "Ver negócios da etapa Visita" })).toHaveAttribute(
    "href",
    "/negocios?ver=lista&etapa=visita",
  );
  await userEvent.click(await button("Subir Visita"));
  expect(screen.queryByRole("alert")).toBeNull();
});

it("stops at 20 stages and 50 labels", async () => {
  stages = stages.toSpliced(1, 0, ...Array.from({ length: 14 }, (_, index) => stage(`e${index}`, `Etapa ${index}`)));
  labels = Array.from({ length: 50 }, (_, index) => ({ ...labels[0], id: `l${index}`, name: `Etiqueta ${index}` }));
  renderSignedIn(<FunnelPage />, everything);
  expect(await screen.findByText("O funil chegou a 20 etapas.")).toBeInTheDocument();
  expect(screen.queryByRole("textbox", { name: "Nova etapa" })).toBeNull();
  expect(await screen.findByText("Você chegou a 50 etiquetas.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Nova etiqueta" })).toBeNull();
});

it("lets who works on customers change only the labels", async () => {
  renderSignedIn(<FunnelPage />, ["customer:read", "customer:write"]);
  expect(await screen.findByText("Só o titular e os administradores mudam as etapas.")).toBeInTheDocument();
  expect(await button("Editar VIP")).toBeInTheDocument();
  expect(section("Etapas").queryByRole("button")).toBeNull();
});

it("shows only the lists to who can only read, and nothing without customers", async () => {
  const { unmount } = renderSignedIn(<FunnelPage />, ["customer:read"]);
  expect(await screen.findByText("VIP")).toBeInTheDocument();
  expect(await screen.findByText("Visita")).toBeInTheDocument();
  expect(screen.queryByRole("button")).toBeNull();
  unmount();
  renderSignedIn(<FunnelPage />, ["finance:access"]);
  expect(screen.getByText("Você não tem permissão para ver esta página.")).toBeInTheDocument();
});

it.each(["move", "rename"])("goes to the next stage when someone else had already removed the one to %s", async (action) => {
  const gone = () => {
    stages = stages.filter(({ id }) => id !== "visita");
    return refuse(404, "not_found", "Registro não encontrado.");
  };
  server.use(http.put("*/api/stages/order", gone), http.patch("*/api/stages/:id", gone));
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button(action === "move" ? "Descer Visita" : "Renomear Visita"));
  if (action === "rename") await userEvent.type(await screen.findByLabelText("Nome da etapa"), " nova{Enter}");
  await waitFor(() => expect(stageNames()).toEqual(["Novo", "Em contato", "Papelada", "Fechado", "Perdido"]));
  await waitFor(() => expect(screen.getByRole("button", { name: "Subir Papelada" }).closest("li")).toHaveFocus());
});

it("creates a label with a name and a color", async () => {
  let sent: unknown;
  server.use(
    http.post("*/api/labels", async ({ request }) => {
      const body = (await request.json()) as Schemas["RegisterLabelBody"];
      sent = body;
      const data = { ...body, id: "nova", contacts: 0, deals: 0 };
      labels = [...labels, data];
      return HttpResponse.json({ data }, { status: 201 });
    }),
  );
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Nova etiqueta"));
  const dialog = within(await screen.findByRole("dialog", { name: "Nova etiqueta" }));
  expect(dialog.getAllByRole("radio")).toHaveLength(8);
  await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
  expect(await dialog.findByText("Dê um nome à etiqueta.")).toBeInTheDocument();
  await userEvent.type(dialog.getByRole("textbox", { name: "Nome" }), "Lançamento");
  await userEvent.click(dialog.getByRole("radio", { name: "Roxo" }));
  expect(dialog.getByText("Lançamento")).toBeInTheDocument();
  await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
  expect(await button("Editar Lançamento")).toBeInTheDocument();
  expect(sent).toEqual({ name: "Lançamento", color: "purple" });
  await waitFor(async () => expect(await button("Nova etiqueta")).toHaveFocus());
});

it("sends only what changed in a label and asks before discarding", async () => {
  let sent: unknown;
  server.use(
    http.patch("*/api/labels/:id", async ({ request }) => {
      sent = await request.json();
      return HttpResponse.json({ data: labels[0] });
    }),
  );
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Editar VIP"));
  await userEvent.click(await screen.findByRole("radio", { name: "Rosa" }));
  await userEvent.keyboard("{Escape}");
  expect(await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Continuar editando" }));
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(sent).toEqual({ color: "pink" }));
});

it("says that a label failed after being discarded", async () => {
  const { release, fail } = heldRequest();
  server.use(http.patch("*/api/labels/:id", fail));
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Editar VIP"));
  await userEvent.click(await screen.findByRole("radio", { name: "Rosa" }));
  await expectFailureAfterDiscarding(screen.getByRole("dialog"), { title: "Editar etiqueta", release });
});

it.each([
  ["Editar etiqueta", "takes the doubt of an edited label away when it is saved again", false],
  ["Nova etiqueta", "keeps the doubt of a new label when another one is created", true],
])("%s: %s", async (title, _, stays) => {
  const { release, fail } = heldRequest();
  const isNew = title === "Nova etiqueta";
  const open = async () => {
    await userEvent.click(await button(isNew ? title : "Editar VIP"));
    const dialog = within(await screen.findByRole("dialog", { name: title }));
    if (isNew) await userEvent.type(dialog.getByLabelText("Nome"), "Permuta");
    else await userEvent.click(dialog.getByRole("radio", { name: "Rosa" }));
    await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
  };
  server.use(http.patch("*/api/labels/:id", fail), http.post("*/api/labels", fail));
  renderSignedIn(<><FunnelPage /><Toaster /></>, everything);
  await open();
  await userEvent.keyboard("{Escape}");
  await userEvent.click(await button("Descartar"));
  release();
  const doubt = `O envio de “${title}” pode ter sido salvo. Confira antes de repetir.`;
  expect(await screen.findByText(doubt)).toBeInTheDocument();
  const saved = () => HttpResponse.json({ data: labels[0] }, { status: isNew ? 201 : 200 });
  server.use(http.patch("*/api/labels/:id", saved), http.post("*/api/labels", saved));
  await open();
  expect(await screen.findByText("Etiqueta salva.")).toBeInTheDocument();
  if (stays) expect(screen.getByText(doubt)).toBeInTheDocument();
  else await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
});

it("says how many use a label before removing it", async () => {
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Remover VIP"));
  expect(await screen.findByRole("alertdialog", { name: "Remover a etiqueta VIP?" })).toHaveTextContent(
    "Ela sai de todos os clientes e negócios. Em uso agora: 3 clientes e 1 negócio.",
  );
  await confirm("Remover etiqueta");
  await waitFor(() => expect(section("Etiquetas").getByText("Revenda").closest("li")).toHaveFocus());
  await userEvent.click(await button("Remover Revenda"));
  await confirm("Remover etiqueta");
  expect(await screen.findByText(/^Nenhuma etiqueta ainda/)).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { name: "Etiquetas" })).toHaveFocus());
});

it("says that a label was already removed by someone else", async () => {
  const error = vi.spyOn(toast, "error");
  server.use(
    http.delete("*/api/labels/:id", () => {
      labels = labels.slice(1);
      return refuse(404, "not_found", "Erro");
    }),
  );
  renderSignedIn(<FunnelPage />, everything);
  await userEvent.click(await button("Remover VIP"));
  await confirm("Remover etiqueta");
  await waitFor(() => expect(error).toHaveBeenCalledWith("Esta etiqueta já foi removida."));
  expect(section("Etiquetas").queryByText("VIP")).toBeNull();
});

const lost = (what: string, list: string) =>
  `Não deu para confirmar se ${what}. Verifique sua conexão e confira a lista de ${list} antes de repetir.`;

it.each([
  ["stage", "Remover Visita", "Remover etapa", "Etapa removida.", lost("a etapa “Visita” foi removida", "etapas")],
  ["label", "Remover VIP", "Remover etiqueta", "Etiqueta removida.", lost("a etiqueta “VIP” foi removida", "etiquetas")],
])("reads the list when the removal of a %s has no answer", async (_, opener, action, done, doubt) => {
  let works = false;
  server.use(
    http.delete("*/api/stages/:id", () => {
      if (works) stages = stages.filter(({ id }) => id !== "visita");
      return HttpResponse.error();
    }),
    http.delete("*/api/labels/:id", () => {
      if (works) labels = labels.slice(1);
      return HttpResponse.error();
    }),
  );
  renderSignedIn(<><FunnelPage /><Toaster /></>, everything);
  await userEvent.click(await button(opener));
  await confirm(action);
  expect(await screen.findByText(doubt)).toBeInTheDocument();
  works = true;
  await userEvent.click(await button(opener));
  await confirm(action);
  expect(await screen.findByText(done)).toBeInTheDocument();
  await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
  expect(screen.queryByRole("button", { name: opener })).not.toBeInTheDocument();
});

it("says that a stage may have been moved, renamed or added when there is no answer", async () => {
  server.use(
    http.put("*/api/stages/order", () => HttpResponse.error()),
    http.patch("*/api/stages/:id", () => HttpResponse.error()),
    http.post("*/api/stages", () => HttpResponse.error()),
  );
  renderSignedIn(<><FunnelPage /><Toaster /></>, everything);
  await userEvent.click(await button("Subir Visita"));
  expect(await screen.findByText(lost("a etapa “Visita” mudou de lugar", "etapas"))).toBeInTheDocument();
  await userEvent.click(await button("Renomear Visita"));
  await userEvent.type(screen.getByRole("textbox", { name: "Nome da etapa" }), " nova{Enter}");
  expect(await screen.findByText(lost("a etapa “Visita” foi renomeada", "etapas"))).toBeInTheDocument();
  expect(screen.getByRole("textbox", { name: "Nome da etapa" })).toHaveValue("Visita nova");
  await userEvent.type(screen.getByRole("textbox", { name: "Nova etapa" }), "Vistoria{Enter}");
  expect(await screen.findByText(lost("a etapa foi adicionada", "etapas"))).toBeInTheDocument();
});

it("goes to the labels when the address asks", async () => {
  window.location.hash = "#etiquetas";
  renderSignedIn(<FunnelPage />, everything);
  await waitFor(() => expect(screen.getByRole("heading", { name: "Etiquetas" })).toHaveFocus());
});

it("says when a list fails, each one on its own", async () => {
  server.use(http.get("*/api/labels", () => refuse(404, "not_found", "Erro")));
  renderSignedIn(<FunnelPage />, everything);
  expect(await screen.findByText("Visita")).toBeInTheDocument();
  expect(await section("Etiquetas").findByText("Não foi possível carregar.")).toBeInTheDocument();
});

describe("what the captor of a property sees", () => {
  const simple = { novo: "received", contato: "in_contact", visita: "visit", papeis: "documentation", fechado: "closed", perdido: "not_advanced" } as const;
  let sent: unknown[];
  const row = (name: string) => screen.getByText(name, { selector: "li p:first-child" }).closest("li");
  const show = (properties = true, permissions = everything) =>
    renderSignedIn(<><FunnelPage /><Toaster /></>, permissions, "agency", properties);
  const openVisita = async () => {
    await userEvent.click(await button("Alterar etapa do captador em Visita"));
    return within(await screen.findByRole("dialog", { name: "Etapa para o captador" }));
  };

  beforeEach(() => {
    sent = [];
    stages = stages.map((one) => ({ ...one, simple_stage: simple[one.id as keyof typeof simple] }));
    server.use(
      http.patch("*/api/stages/:id", async ({ params, request }) => {
        const body = (await request.json()) as Partial<Schemas["StageDto"]>;
        sent.push(body);
        stages = stages.map((one) => (one.id === params.id ? { ...one, ...body } : one));
        return HttpResponse.json({ data: stages.find(({ id }) => id === params.id) });
      }),
    );
  });

  it("is under each stage, fixed in the fixed ones", async () => {
    show();
    expect(await screen.findByText(/^O captador de um imóvel vê só estas etapas, .* a inicial do sobrenome\.$/)).toBeInTheDocument();
    expect(row("Novo")).toHaveTextContent("Para o captador: Recebida");
    expect(row("Papelada")).toHaveTextContent("Para o captador: Documentação");
    expect(row("Fechado")).toHaveTextContent("Para o captador: Fechado");
    expect(row("Perdido")).toHaveTextContent("Para o captador: Não avançou");
    expect(screen.queryByRole("button", { name: /^Alterar etapa do captador em (Novo|Fechado|Perdido)$/ })).toBeNull();
  });

  it("is changed without changing the name, and gives the focus back", async () => {
    show();
    const sheet = await openVisita();
    expect(sheet.getAllByRole("radio").map((radio) => radio.getAttribute("value"))).toEqual(["in_contact", "visit", "proposal", "documentation"]);
    expect(sheet.getByRole("radio", { name: "Visita" })).toBeChecked();
    await userEvent.click(sheet.getByRole("radio", { name: "Proposta" }));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Etapa para o captador alterada.")).toBeInTheDocument();
    expect(sent).toEqual([{ simple_stage: "proposal" }]);
    expect(row("Visita")).toHaveTextContent("Para o captador: Proposta");
    await waitFor(async () => expect(await button("Alterar etapa do captador em Visita")).toHaveFocus());
  });

  it("keeps the choice after a failure, and closes when the stage is gone", async () => {
    show();
    const sheet = await openVisita();
    server.use(http.patch("*/api/stages/:id", () => refuse(500, "internal", "x")));
    await userEvent.click(sheet.getByRole("radio", { name: "Proposta" }));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await sheet.findByRole("alert")).toBeInTheDocument();
    expect(sheet.getByRole("radio", { name: "Proposta" })).toBeChecked();
    server.use(http.patch("*/api/stages/:id", () => refuse(404, "not_found", "x")));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Esta etapa já foi removida.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("is said of a new stage", async () => {
    server.use(
      http.post("*/api/stages", () => {
        const data = { ...stage("nova", "Vistoria"), simple_stage: "documentation" as const };
        stages = stages.toSpliced(-2, 0, data);
        return HttpResponse.json({ data }, { status: 201 });
      }),
    );
    show();
    await userEvent.type(await screen.findByLabelText("Nova etapa"), "Vistoria");
    await userEvent.click(await button("Adicionar etapa"));
    expect(await screen.findByText("Vistoria, posição 5 de 7. Para o captador: Documentação.")).toBeInTheDocument();
  });

  it.each([
    ["while Imóveis is off", false, everything, 0],
    ["to who only reads, without the button", true, ["customer:read"], 6],
  ])("shows %s", async (_, properties, permissions, lines) => {
    show(properties, permissions);
    await screen.findByText("Papelada");
    expect(screen.queryAllByText(/^Para o captador:/)).toHaveLength(lines);
    expect(screen.queryByRole("button", { name: /captador/ })).toBeNull();
  });
});

describe("the stages of rentals", () => {
  const rental = (id: string, name: string, kind: Schemas["StageKindDto"] = "open") => ({ ...stage(id, name, kind), funnel: "rent" as const });
  const rentals = () => within(screen.getByRole("region", { name: "Etapas de aluguel" }));

  it("are not there in an account without them", async () => {
    renderSignedIn(<FunnelPage />, everything);
    await button("Renomear Visita");
    expect(screen.queryByRole("region", { name: "Etapas de aluguel" })).not.toBeInTheDocument();
  });

  it("are changed apart from the ones of sales", async () => {
    const sent: unknown[] = [];
    stages = [
      ...stages,
      rental("novo-l", "Novo", "new"),
      rental("visita-l", "Visita"),
      rental("contrato", "Contrato", "documentation"),
      rental("alugado", "Alugado", "closed"),
      rental("perdido-l", "Perdido", "lost"),
    ];
    server.use(
      http.put("*/api/stages/order", async ({ request }) => {
        sent.push(await request.json());
        const at = stages.findIndex(({ id }) => id === "visita-l");
        stages = stages.with(at, stages[at + 1]!).with(at + 1, stages[at]!);
        return HttpResponse.json({ data: stages });
      }),
      http.post("*/api/stages", async ({ request }) => {
        const body = (await request.json()) as Schemas["StageBody"];
        sent.push(body);
        const made = rental("vistoria", body.name!);
        stages = stages.toSpliced(-2, 0, made);
        return HttpResponse.json({ data: made }, { status: 201 });
      }),
    );
    renderSignedIn(<FunnelPage />, everything);
    await userEvent.click(await button("Descer Visita, de aluguel"));
    await waitFor(() => expect(sent).toEqual([{ stage_ids: ["contrato", "visita-l"] }]));
    await userEvent.type(rentals().getByRole("textbox", { name: "Nova etapa de aluguel" }), "Vistoria{Enter}");
    await waitFor(() => expect(sent[1]).toEqual({ name: "Vistoria", funnel: "rent" }));
    expect(await rentals().findByText("Vistoria")).toBeInTheDocument();
    expect(stageNames()).toEqual(["Novo", "Em contato", "Visita", "Papelada", "Fechado", "Perdido"]);
  });
});
