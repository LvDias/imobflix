import { useRef, useState } from "react";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { expectFailureAfterDiscarding, heldRequest } from "@/test/late-failure";
import { server } from "@/test/server";
import { businessDate } from "@/components/shared/business-date";
import { Toaster } from "@/components/ui/sonner";
import { FollowUpItem } from "./follow-up-item";
import { FollowUpProvider, NewFollowUpButton, type FollowUp, type FollowUpSource } from "./follow-ups";
import { ApiError } from "@/lib/api/client";
import { ana, bia, member, refusal, renderSignedIn, serveMembers } from "./test-support";

const late: FollowUp = {
  id: "ligar",
  action: "Ligar para confirmar a visita",
  due_on: "2026-12-21",
  contact: { id: "bia", name: "Bia Inventada" },
  deal: { id: "negocio", property_title: "Apartamento Exemplo" },
  assignee: { id: "membro-caio", name: "Caio Teste" },
};
const next: FollowUp = {
  id: "enviar",
  action: "Enviar a planta",
  due_on: "2026-12-23",
  due_time: "14:00:00",
  contact: { id: "bia", name: "Bia Inventada" },
  assignee: ana,
};

function Example({
  change = {},
  fixed,
  items = [late, next],
  handOver,
  reach,
}: {
  change?: Partial<FollowUpSource>;
  fixed?: React.ComponentProps<typeof FollowUpProvider>["fixed"];
  items?: FollowUp[];
  handOver?: boolean;
  reach?: boolean;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [shown, setShown] = useState(items);
  const drop = (id: string) => setShown((all) => all.filter((item) => item.id !== id));
  const source: FollowUpSource = {
    searchContacts: async () => [bia],
    openDeals: async () => [{ id: "outro", property_title: "Casa Exemplo" }],
    create: async () => {},
    update: async () => {},
    reload: async () => {},
    ...change,
    complete: async (id, result) => {
      await change.complete?.(id, result);
      drop(id);
    },
    remove: async (followUp) => {
      await change.remove?.(followUp);
      drop(followUp.id);
    },
  };
  return (
    <FollowUpProvider source={source} fixed={fixed}>
      <h2 ref={headingRef} tabIndex={-1}>
        Follow-ups
      </h2>
      <NewFollowUpButton />
      <ul>
        {shown.map((followUp) => (
          <FollowUpItem key={followUp.id} followUp={followUp} headingRef={headingRef} handOver={handOver} reach={reach} />
        ))}
      </ul>
      <Toaster />
    </FollowUpProvider>
  );
}

const press = (name: string | RegExp) => userEvent.click(screen.getByRole("button", { name }));
const pressRemove = async (action: string) => {
  await press(`Editar: ${action}`);
  await userEvent.click(await screen.findByRole("button", { name: "Remover follow-up" }));
};
const item = (action: string) => screen.getByText(action).closest("li");
const closed = () => waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

async function fillNew() {
  await press("Novo follow-up");
  await userEvent.type(await screen.findByLabelText("O que fazer?"), "Ligar");
  await press("Amanhã");
  expect(await screen.findByRole("radio", { name: "Ana Exemplo (você)" })).toBeChecked();
  await screen.findByRole("option", { name: "Casa Exemplo" });
  return screen.getByRole("dialog");
}

describe("follow-ups", () => {
  beforeEach(() => {
    vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
    serveMembers();
    vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
    return () => vi.useRealTimers();
  });

  it("shows when it is late, whose it is, and links the customer and the deal", async () => {
    renderSignedIn(<Example />);
    await screen.findByText("Responsável: Caio Teste");
    expect(item(late.action)).toHaveTextContent("AtrasadoOntem");
    expect(item(late.action)).toHaveTextContent("Responsável: Caio Teste");
    expect(item(next.action)).toHaveTextContent("Amanhã às 14:00");
    expect(item(next.action)).not.toHaveTextContent("Responsável");
    expect(screen.getAllByRole("link", { name: "Bia Inventada" })[0]).toHaveAttribute("href", "/clientes/bia");
    expect(screen.getByRole("link", { name: "Apartamento Exemplo" })).toHaveAttribute("href", "/negocios/negocio");
  });

  it("writes to the customer and calls them, after Concluir, only where it is asked for and the number came", async () => {
    const whatsapp = "+5562999990000";
    const items: FollowUp[] = [
      { ...late, contact: { ...late.contact, whatsapp } },
      { ...next, contact: { id: "caio", name: "Caio Inventado", whatsapp: null } },
    ];
    const { unmount } = renderSignedIn(<Example items={items} reach />);
    await screen.findByText("Responsável: Caio Teste");
    const row = within(item(late.action)!);
    const write = row.getByRole("link", { name: "Escrever no WhatsApp: Bia Inventada (abre em nova aba)" });
    expect(write).toHaveTextContent(/^WhatsApp$/);
    // The text of the follow-up is for who writes it: it does not go in the message.
    expect(write).toHaveAttribute("href", "https://wa.me/5562999990000");
    const call = row.getByRole("link", { name: "Ligar: Bia Inventada" });
    expect(call).toHaveAttribute("href", `tel:${whatsapp}`);
    const actions = ["Concluir", "WhatsApp", "Ligar"];
    expect([...write.parentElement!.children].map(({ textContent }) => textContent)).toEqual(actions);
    expect(screen.getAllByRole("link", { name: /WhatsApp|Ligar/ })).toEqual([write, call]);
    unmount();

    renderSignedIn(<Example items={items} />);
    await screen.findByText("Responsável: Caio Teste");
    expect(screen.queryByRole("link", { name: /WhatsApp|Ligar/ })).not.toBeInTheDocument();
  });

  it("completes with a result and moves the focus to the next one", async () => {
    const complete = vi.fn(async () => {});
    renderSignedIn(<Example change={{ complete }} />);
    await press(`Concluir: ${late.action}`);
    const sheet = await screen.findByRole("dialog", { name: "Concluir follow-up" });
    expect(within(sheet).queryByRole("radiogroup")).not.toBeInTheDocument();
    await userEvent.type(within(sheet).getByLabelText("Como foi? (opcional)"), "Visita confirmada");
    expect(within(sheet).getByRole("radio", { name: "Anotação" })).toBeChecked();
    expect(within(sheet).queryByRole("radio", { name: "Proposta" })).not.toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("radio", { name: "Ligação" }));
    await press("Concluir");
    await closed();
    expect(complete).toHaveBeenCalledWith("ligar", { kind: "call", text: "Visita confirmada" });
    await waitFor(() => expect(item(next.action)).toHaveFocus());
  });

  it("opens the next follow-up already filled, and giving it up does not undo the first", async () => {
    const create = vi.fn(async () => {});
    const complete = vi.fn(async () => {});
    const select = vi.spyOn(HTMLInputElement.prototype, "select");
    renderSignedIn(<Example change={{ create, complete }} items={[late]} />);
    await press(`Concluir: ${late.action}`);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar o próximo follow-up" }));
    await press("Concluir");
    const sheet = await screen.findByRole("dialog", { name: "Novo follow-up" });
    expect(complete).toHaveBeenCalledWith("ligar", null);
    const text = within(sheet).getByLabelText<HTMLInputElement>("O que fazer?");
    expect(text).toHaveFocus();
    expect(text).toHaveValue(late.action);
    // user-event loses the selection when the form writes the same value again: e2e/agenda.spec.ts types over it.
    expect(select.mock.contexts).toEqual([text]);
    expect(screen.queryByRole("link", { name: "Abrir negócio" })).not.toBeInTheDocument();
    expect(within(sheet).getByText("Bia Inventada")).toBeInTheDocument();
    expect(within(sheet).getByLabelText("Negócio (opcional)")).toHaveValue("negocio");
    expect(await within(sheet).findByRole("radio", { name: "Caio Teste" })).toBeChecked();
    select.mockRestore();
    await press("Cancelar");
    await closed();
    expect(create).not.toHaveBeenCalled();
    expect(screen.queryByText(late.action)).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Follow-ups" })).toHaveFocus());
  });

  it("creates the next one with the same text", async () => {
    const create = vi.fn(async () => {});
    renderSignedIn(<Example change={{ create }} items={[late]} />);
    await press(`Concluir: ${late.action}`);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar o próximo follow-up" }));
    await press("Concluir");
    await screen.findByRole("dialog", { name: "Novo follow-up" });
    await press("Amanhã");
    await screen.findByRole("radio", { name: "Caio Teste" });
    await press("Salvar");
    await closed();
    expect(create).toHaveBeenCalledWith(expect.objectContaining({ action: late.action, due_on: businessDate(1) }), expect.any(String));
  });

  it.each([
    ["after a try without an answer", true],
    ["not when somebody was faster", false],
  ])("still opens the next one when the API says that it was already completed: %s", async (_, isLost) => {
    const complete = vi.fn<FollowUpSource["complete"]>(() => Promise.reject(refusal(409)));
    if (isLost) complete.mockRejectedValueOnce(new Error("rede"));
    const create = vi.fn(async () => {});
    renderSignedIn(<Example change={{ complete, create }} items={[late]} />);
    await press(`Concluir: ${late.action}`);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar o próximo follow-up" }));
    await press("Concluir");
    if (isLost) {
      await screen.findByRole("alert");
      await press("Concluir");
    }
    const notice = "Este follow-up já foi concluído ou mudou em outro lugar. Confira na lista.";
    expect((await screen.findAllByText(notice))[0]).toBeInTheDocument();
    if (isLost) {
      const sheet = await screen.findByRole("dialog", { name: "Novo follow-up" });
      expect(within(sheet).getByLabelText("O que fazer?")).toHaveValue(late.action);
    } else await closed();
    expect(create).not.toHaveBeenCalled();
  });

  it.each([
    ["with a deal", late, undefined, 1],
    ["without a deal", next, undefined, 0],
    ["in the page of the deal", late, { deal: late.deal }, 0],
  ])("leads to the deal from the notice of a completed one: %s", async (_, followUp, fixed, links) => {
    renderSignedIn(<Example items={[followUp]} fixed={fixed} />);
    await press(`Concluir: ${followUp.action}`);
    await screen.findByRole("dialog", { name: "Concluir follow-up" });
    await press("Concluir");
    await closed();
    expect(await screen.findByText("Follow-up concluído.")).toBeInTheDocument();
    const way = screen.queryAllByRole("link", { name: "Abrir negócio" });
    expect(way).toHaveLength(links);
    for (const link of way) expect(link).toHaveAttribute("href", "/negocios/negocio");
  });

  it.each([
    ["with the properties", true, undefined, "Em uma visita, escreva qual é o imóvel."],
    ["of a deal, which already has its property", true, { contact: bia, deal: { id: "negocio", property_title: "Apartamento Exemplo" } }, ""],
    ["with the properties turned off", false, undefined, ""],
  ])("asks for the property of a visit: %s", async (_, enabled, fixed, text) => {
    renderSignedIn(<Example fixed={fixed} />, ["customer:read", "property:read"], "individual", enabled);
    await press("Novo follow-up");
    expect(await screen.findByLabelText("O que fazer?")).toHaveAccessibleDescription(text);
  });

  it("creates one for a customer found by search", async () => {
    const create = vi.fn(async () => {});
    renderSignedIn(<Example change={{ create }} />);
    await press("Novo follow-up");
    await screen.findByRole("dialog", { name: "Novo follow-up" });
    await press("Salvar");
    expect(await screen.findByText("Escreva o que precisa ser feito.")).toBeInTheDocument();
    expect(screen.getByText("Informe uma data válida.")).toBeInTheDocument();
    expect(screen.getByText("Escolha um cliente.")).toBeInTheDocument();
    expect(await screen.findByRole("radio", { name: "Ana Exemplo (você)" })).toBeChecked();
    await userEvent.type(screen.getByLabelText("O que fazer?"), "Marcar visita");
    await press("Amanhã");
    await userEvent.type(screen.getByRole("searchbox", { name: "Buscar cliente" }), "bia");
    await userEvent.click(await screen.findByRole("button", { name: /Bia Inventada/ }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Trocar cliente: Bia Inventada" })).toHaveFocus());
    await screen.findByRole("option", { name: "Casa Exemplo" });
    await userEvent.selectOptions(screen.getByLabelText("Negócio (opcional)"), "Casa Exemplo");
    await press("Salvar");
    await closed();
    expect(create).toHaveBeenCalledWith({
      action: "Marcar visita",
      due_on: businessDate(1),
      due_time: null,
      assignee_id: "membro-ana",
      contact_id: "bia",
      deal_id: "outro",
    }, expect.any(String));
    await waitFor(() => expect(screen.getByRole("button", { name: "Novo follow-up" })).toHaveFocus());
  });

  it("moves the focus as soon as the customer changes, and never takes it back from who moved on", async () => {
    renderSignedIn(<Example />);
    await press("Novo follow-up");
    await userEvent.type(await screen.findByRole("searchbox", { name: "Buscar cliente" }), "bia");
    const found = await screen.findByRole("button", { name: /Bia Inventada/ });
    // A loaded machine: the frames come only after the person moved on.
    const frames: (() => void)[] = [];
    vi.stubGlobal("requestAnimationFrame", (callback: () => void) => frames.push(callback));
    await userEvent.click(found);
    const change = screen.getByRole("button", { name: "Trocar cliente: Bia Inventada" });
    expect(change).toHaveFocus();
    const save = screen.getByRole("button", { name: "Salvar" });
    act(() => save.focus());
    act(() => {
      while (frames.length > 0) frames.shift()?.();
    });
    expect(save).toHaveFocus();
    await userEvent.click(change);
    expect(screen.getByRole("searchbox", { name: "Buscar cliente" })).toHaveFocus();
  });

  it("repeats the code when the same content is sent again after a lost answer, and only then", async () => {
    const codes: string[] = [];
    const create = vi.fn(async (_: unknown, actionId: string) => {
      codes.push(actionId);
      if (codes.length < 4) throw new TypeError("Failed to fetch");
    });
    renderSignedIn(<Example change={{ create }} fixed={{ contact: bia }} />);
    const save = async (times: number) => {
      await press("Salvar");
      await waitFor(() => expect(create).toHaveBeenCalledTimes(times));
    };
    await fillNew();
    await save(1);
    await screen.findByRole("button", { name: "Salvar" });
    await save(2);
    await screen.findByRole("button", { name: "Salvar" });
    await userEvent.type(screen.getByLabelText("O que fazer?"), " cedo");
    await save(3);
    await screen.findByRole("button", { name: "Salvar" });
    await save(4);
    await closed();
    // A new form is another follow-up, even with the same words.
    await fillNew();
    await save(5);
    await closed();
    expect(codes[1]).toBe(codes[0]);
    expect(codes[2]).not.toBe(codes[0]);
    expect(codes[3]).toBe(codes[2]);
    expect(codes[4]).not.toBe(codes[0]);
  }, 20_000);

  it("leads to registering a customer that the search does not find, without losing the form", async () => {
    let people: Awaited<ReturnType<FollowUpSource["searchContacts"]>> = [];
    const again = heldRequest();
    const searchContacts = vi.fn(async () => {
      if (searchContacts.mock.calls.length > 1) await again.held;
      return people;
    });
    renderSignedIn(<Example change={{ searchContacts }} />, ["customer:read", "customer:write"]);
    await press("Novo follow-up");
    await userEvent.type(await screen.findByRole("searchbox", { name: "Buscar cliente" }), "bia");
    const link = await screen.findByRole("link", { name: "Cadastre em Clientes antes. (abre em nova aba)" });
    expect(link).toHaveAttribute("href", "/clientes?novo=1");
    expect(link).toHaveAttribute("target", "_blank");
    people = [{ ...bia, profiles: [] }];
    act(() => link.focus());
    // Back from the other tab: the link stays while the search is read again.
    act(() => void document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    await waitFor(() => expect(searchContacts).toHaveBeenCalledTimes(2));
    expect(link).toHaveFocus();
    again.release();
    expect(await screen.findByRole("button", { name: /Bia Inventada/ })).toBeInTheDocument();
    expect(screen.getByRole("searchbox", { name: "Buscar cliente" })).toHaveFocus();
  });

  it("does not say that there is no deal while they load, and saving waits for them", async () => {
    const { held, release } = heldRequest();
    const create = vi.fn(async () => {});
    renderSignedIn(<Example change={{ create, openDeals: () => held.then(() => []) }} fixed={{ contact: bia }} />);
    await press("Novo follow-up");
    expect(await screen.findByRole("option", { name: "Carregando…" })).toBeInTheDocument();
    expect(await screen.findByRole("radio", { name: "Ana Exemplo (você)" })).toBeChecked();
    await userEvent.type(screen.getByLabelText("O que fazer?"), "Marcar visita");
    await press("Amanhã");
    await press("Salvar");
    expect(await screen.findByRole("button", { name: "Salvando…" })).toBeInTheDocument();
    expect(create).not.toHaveBeenCalled();
    release();
    await closed();
    expect(create).toHaveBeenCalledOnce();
  });

  describe("saved before the members arrive", () => {
    const self = member("membro-ana", "Ana Exemplo", true);
    const caio = member("membro-caio", "Caio Teste");
    const answer = (...members: (typeof self)[]) =>
      HttpResponse.json({ data: members, meta: { page: 1, per_page: 100, total: members.length } });
    const fill = async (respond: () => Response) => {
      const { held, release } = heldRequest();
      server.use(http.get("*/api/members", () => held.then(respond)));
      const create = vi.fn(async () => {});
      renderSignedIn(<Example change={{ create }} fixed={{ contact: bia }} />);
      await press("Novo follow-up");
      await userEvent.type(await screen.findByLabelText("O que fazer?"), "Marcar visita");
      await press("Amanhã");
      return { create, release };
    };

    it("waits for them and saves for the person themself, in one click", async () => {
      const { create, release } = await fill(() => answer(caio, self));
      await press("Salvar");
      expect(await screen.findByRole("button", { name: "Salvando…" })).toBeInTheDocument();
      expect(screen.queryByText("Escolha o responsável.")).not.toBeInTheDocument();
      expect(create).not.toHaveBeenCalled();
      release();
      await closed();
      expect(create).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({ action: "Marcar visita", assignee_id: "membro-ana", contact_id: "bia" }),
        expect.any(String),
      );
    });

    it("says at once what else is missing, and keeps saying it", async () => {
      const { create, release } = await fill(() => answer(caio, self));
      await userEvent.clear(screen.getByLabelText("O que fazer?"));
      await press("Salvar");
      expect(await screen.findByText("Escreva o que precisa ser feito.")).toBeInTheDocument();
      release();
      expect(await screen.findByRole("radio", { name: "Ana Exemplo (você)" })).toBeChecked();
      expect(screen.getByText("Escreva o que precisa ser feito.")).toBeInTheDocument();
      expect(create).not.toHaveBeenCalled();
    });

    it("says what is missing when they cannot be read, and keeps what was typed", async () => {
      const { create, release } = await fill(() => HttpResponse.json({}, { status: 500 }));
      await press("Salvar");
      release();
      expect(await screen.findByText("Escolha o responsável.")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Tentar novamente" })).toBeInTheDocument();
      expect(screen.getByLabelText("O que fazer?")).toHaveValue("Marcar visita");
      expect(create).not.toHaveBeenCalled();
    });

    it("gives up when the person goes on typing, and loses nothing", async () => {
      const { create, release } = await fill(() => answer(caio, self));
      await press("Salvar");
      await screen.findByRole("button", { name: "Salvando…" });
      await userEvent.type(screen.getByLabelText("O que fazer?"), " no sábado");
      expect(screen.getByRole("button", { name: "Salvar" })).toBeInTheDocument();
      release();
      expect(await screen.findByRole("radio", { name: "Ana Exemplo (você)" })).toBeChecked();
      expect(create).not.toHaveBeenCalled();
      await press("Salvar");
      await closed();
      expect(create).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ action: "Marcar visita no sábado" }), expect.any(String));
    });

    it("sends nothing while it asks whether to discard, nor after going back to edit", async () => {
      const { create, release } = await fill(() => answer(self));
      await press("Salvar");
      await screen.findByRole("button", { name: "Salvando…" });
      await userEvent.keyboard("{Escape}");
      await screen.findByRole("alertdialog");
      release();
      await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
      await press("Continuar editando");
      expect(await screen.findByRole("radio", { name: "Ana Exemplo (você)" })).toBeChecked();
      expect(screen.getByRole("button", { name: "Salvar" })).toBeInTheDocument();
      expect(create).not.toHaveBeenCalled();
    });

    it("still asks for someone when the person cannot be in charge", async () => {
      const { create, release } = await fill(() => answer(caio));
      await press("Salvar");
      release();
      expect(await screen.findByRole("radio", { name: "Caio Teste" })).not.toBeChecked();
      expect(await screen.findByText("Escolha o responsável.")).toBeInTheDocument();
      expect(create).not.toHaveBeenCalled();
    });

    it("saves nothing when it was discarded while waiting", async () => {
      const { create, release } = await fill(() => answer(self));
      await press("Salvar");
      await userEvent.keyboard("{Escape}");
      await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
      release();
      await closed();
      await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
      expect(create).not.toHaveBeenCalled();
    });
  });

  it("keeps the customer and the deal fixed when it starts from them, and accepts a past date", async () => {
    const create = vi.fn(async () => {});
    renderSignedIn(<Example change={{ create }} fixed={{ contact: late.contact, deal: late.deal }} items={[]} />);
    await press("Novo follow-up");
    const sheet = await screen.findByRole("dialog");
    expect(within(sheet).queryByRole("searchbox")).not.toBeInTheDocument();
    expect(within(sheet).queryByRole("button", { name: /Trocar/ })).not.toBeInTheDocument();
    expect(within(sheet).getByText("Apartamento Exemplo")).toBeInTheDocument();
    await userEvent.type(within(sheet).getByLabelText("O que fazer?"), "Ligar");
    fireEvent.change(within(sheet).getByLabelText("Data"), { target: { value: businessDate(-3) } });
    expect(
      await within(sheet).findByText("Esta data já passou. O follow-up vai aparecer como atrasado."),
    ).toBeInTheDocument();
    await press("Salvar");
    await waitFor(() =>
      expect(create).toHaveBeenCalledWith(
        expect.objectContaining({ contact_id: "bia", deal_id: "negocio" }),
        expect.any(String),
      ),
    );
  });

  it("says that a time of today has passed, without calling it late", async () => {
    renderSignedIn(<Example items={[]} />);
    await press("Novo follow-up");
    const sheet = within(await screen.findByRole("dialog"));
    const time = sheet.getByLabelText("Horário (opcional)");
    expect(time).toHaveAccessibleDescription("Só fica atrasado no dia seguinte.");
    await userEvent.click(sheet.getByRole("button", { name: "Hoje" }));
    // It is 12:00 in São Paulo.
    fireEvent.change(time, { target: { value: "12:00" } });
    expect(time).toHaveAccessibleDescription("Só fica atrasado no dia seguinte.");
    fireEvent.change(time, { target: { value: "11:59" } });
    expect(time).toHaveAccessibleDescription("Este horário já passou. O follow-up fica em Hoje.");
    expect(sheet.queryByText(/vai aparecer como atrasado/)).not.toBeInTheDocument();
    fireEvent.change(sheet.getByLabelText("Data"), { target: { value: businessDate(-1) } });
    expect(sheet.getByText("Esta data já passou. O follow-up vai aparecer como atrasado.")).toBeInTheDocument();
    expect(time).toHaveAccessibleDescription("Só fica atrasado no dia seguinte.");
  });

  it.each([
    ["deal", 0],
    ["full", 1],
    [undefined, 1],
  ] as const)("links to the record only for who can open it (%s)", async (access, links) => {
    renderSignedIn(<Example items={[{ ...next, contact: { ...next.contact, access } }]} />);
    expect(await screen.findByText(next.contact.name)).toBeInTheDocument();
    expect(screen.queryAllByRole("link", { name: next.contact.name })).toHaveLength(links);
  });

  it("edits the text of one without anyone in charge and keeps it so", async () => {
    const update = vi.fn(async () => {});
    renderSignedIn(<Example items={[{ ...next, assignee: null }]} change={{ update }} />);
    await press(`Editar: ${next.action}`);
    expect(await screen.findByRole("radio", { name: "Sem responsável" })).toBeChecked();
    await userEvent.type(screen.getByLabelText("O que fazer?"), " baixa");
    await press("Salvar");
    await closed();
    expect(update).toHaveBeenCalledWith("enviar", expect.objectContaining({ action: "Enviar a planta baixa", assignee_id: null }), expect.objectContaining({ assignee_id: null }));
  });

  it("asks for the person in charge in the next one, and takes the focus there", async () => {
    const create = vi.fn(async () => {});
    renderSignedIn(<Example items={[{ ...next, assignee: null }]} change={{ create }} />);
    await press(`Concluir: ${next.action}`);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar o próximo follow-up" }));
    await press("Concluir");
    await screen.findByRole("dialog", { name: "Novo follow-up" });
    await userEvent.type(screen.getByLabelText("O que fazer?"), "Ligar");
    await press("Hoje");
    await screen.findByRole("radio", { name: "Caio Teste" });
    expect(screen.queryByRole("radio", { name: "Sem responsável" })).not.toBeInTheDocument();
    await press("Salvar");
    expect(await screen.findByText("Escolha o responsável.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("radiogroup", { name: "Responsável" })).toContainElement(document.activeElement as HTMLElement));
    expect(create).not.toHaveBeenCalled();
  });

  it("warns that the time of one of today already passed", async () => {
    renderSignedIn(<Example items={[{ ...next, due_on: businessDate(), due_time: "00:00" }]} />);
    await press(`Editar: ${next.action}`);
    expect(await screen.findByText(/^Este horário já passou/)).toBeInTheDocument();
  });

  it("edits with what was saved", async () => {
    const update = vi.fn(async () => {});
    renderSignedIn(<Example change={{ update }} />);
    await press(`Editar: ${next.action}`);
    const sheet = await screen.findByRole("dialog", { name: "Editar follow-up" });
    await waitFor(() => expect(within(sheet).getByRole("heading", { name: "Editar follow-up" })).toHaveFocus());
    expect(within(sheet).getByLabelText("Horário (opcional)")).toHaveValue("14:00");
    await userEvent.type(within(sheet).getByLabelText("O que fazer?"), " baixa");
    await press("Salvar");
    await closed();
    const seen = {
      action: next.action,
      due_on: next.due_on,
      due_time: "14:00",
      assignee_id: "membro-ana",
      contact_id: "bia",
      deal_id: null,
    };
    expect(update).toHaveBeenCalledWith("enviar", { ...seen, action: "Enviar a planta baixa" }, seen);
    await waitFor(() => expect(screen.getByRole("button", { name: `Editar: ${next.action}` })).toHaveFocus());
  });

  // 01:00 of the 23rd in London is still the 22nd in São Paulo.
  it.each([
    ["the person themself, for tomorrow", ana, "2026-12-23", "Follow-up salvo. Ele aparece no Início em 23/12/2026."],
    ["somebody else", late.assignee, "2026-12-23", "Follow-up salvo para 23/12/2026."],
    ["nobody", null, "2026-12-23", "Follow-up salvo para 23/12/2026."],
    ["the person themself, for today", ana, "2026-12-22", "Follow-up salvo."],
  ])("says the day when it is not shown today, without a name: %s", async (_, assignee, due_on, said) => {
    vi.setSystemTime(new Date("2026-12-23T01:00:00Z"));
    renderSignedIn(<Example items={[{ ...next, due_on, assignee }]} />);
    await userEvent.click(screen.getByRole("button", { name: /^Editar/ }));
    const sheet = within(await screen.findByRole("dialog", { name: "Editar follow-up" }));
    await userEvent.type(sheet.getByLabelText("O que fazer?"), " baixa");
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText(said)).toBeInTheDocument();
  });

  it("keeps the follow-up, and says why, when the removal fails", async () => {
    renderSignedIn(<Example change={{ remove: () => Promise.reject(refusal(503)) }} />);
    await pressRemove(late.action);
    await press("Cancelar");
    expect(await screen.findByRole("dialog", { name: "Editar follow-up" })).toBeInTheDocument();
    await press("Remover follow-up");
    await press("Remover");
    await closed();
    expect(screen.queryByText("Follow-up removido.")).not.toBeInTheDocument();
    expect(
      await screen.findByText(
        `Não deu para confirmar se o follow-up “${late.action}” foi removido. Confira os follow-ups do cliente antes de repetir.`,
      ),
    ).toBeInTheDocument();
    expect(item(late.action)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: `Editar: ${late.action}` })).toHaveFocus());
  });

  it("removes after asking and moves the focus on", async () => {
    renderSignedIn(<Example />);
    await pressRemove(late.action);
    const dialog = await screen.findByRole("alertdialog", { name: "Remover este follow-up?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(item(next.action)).toHaveFocus());
    expect(screen.queryByText(late.action)).not.toBeInTheDocument();
  });

  async function removeOne(followUp: FollowUp, create: FollowUpSource["create"]) {
    renderSignedIn(<Example items={[followUp]} change={{ create }} />);
    await pressRemove(followUp.action);
    const dialog = await screen.findByRole("alertdialog", { name: "Remover este follow-up?" });
    expect(dialog).toHaveAccessibleDescription(
      `“${followUp.action}”. Data: Amanhã às 14:00. ${
        followUp.assignee ? "Depois de remover, você tem alguns segundos para desfazer." : "Não dá para desfazer."
      }`,
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await screen.findByText("Follow-up removido.");
  }
  const removed = {
    action: next.action,
    due_on: next.due_on,
    due_time: "14:00",
    assignee_id: ana.id,
    contact_id: "bia",
    deal_id: null,
  };

  it("undoes a removal with an equal open follow-up, and trying again after no answer repeats the code", async () => {
    const create = vi.fn(async () => {});
    create.mockRejectedValueOnce(new TypeError("Failed to fetch"));
    await removeOne(next, create);
    const heading = screen.getByRole("heading", { name: "Follow-ups" });
    await waitFor(() => expect(heading).toHaveFocus());
    await press("Desfazer");
    expect(heading).toHaveFocus();
    expect(
      await screen.findByText(
        "Não deu para confirmar se o follow-up voltou. Verifique sua conexão e toque em Tentar de novo: ele não vai repetir.",
      ),
    ).toBeInTheDocument();
    await press("Tentar de novo");
    expect(await screen.findByText("O follow-up voltou para a lista.")).toBeInTheDocument();
    const code = (create.mock.calls as unknown[][])[0]?.[1];
    expect(code).toEqual(expect.any(String));
    expect(create.mock.calls).toEqual([
      [removed, code],
      [removed, code],
    ]);
  });

  it("says why a removed follow-up did not come back", async () => {
    await removeOne(next, () => Promise.reject(refusal(422, "assignee_id", "Escolha um responsável que faz parte da conta.")));
    await press("Desfazer");
    expect(
      await screen.findByText("O follow-up não voltou. Escolha um responsável que faz parte da conta."),
    ).toBeInTheDocument();
  });

  it("offers no undoing without a person in charge, whom the API asks for", async () => {
    await removeOne({ ...next, assignee: null }, async () => {});
    expect(screen.queryByRole("button", { name: "Desfazer" })).not.toBeInTheDocument();
  });

  it.each([
    [404, "Este follow-up já foi concluído ou removido."],
    [409, "Este follow-up já foi concluído ou mudou em outro lugar. Confira na lista."],
  ])("reloads the list when someone was faster (%s)", async (status, message) => {
    let listUpdated = () => {};
    const reload = vi.fn(() => new Promise<void>((resolve) => (listUpdated = resolve)));
    renderSignedIn(<Example change={{ reload, complete: () => Promise.reject(refusal(status)) }} />);
    await press(`Concluir: ${late.action}`);
    await screen.findByRole("dialog");
    await press("Concluir");
    expect((await screen.findAllByText(message))[0]).toBeInTheDocument();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    listUpdated();
    await closed();
    expect(reload).toHaveBeenCalledOnce();
  });

  it.each([
    ["Concluir", "Como foi? (opcional)", "Concluir", 409, "Este follow-up já foi concluído ou mudou em outro lugar. Confira na lista."],
    ["Editar", "O que fazer?", "Salvar", 404, "Este follow-up já foi concluído ou removido."],
  ])("keeps what was typed when %s comes after the other device", async (action, field, send, status, message) => {
    const reload = vi.fn(async () => {});
    const refuse = () => Promise.reject(refusal(status));
    renderSignedIn(<Example change={{ reload, complete: refuse, update: refuse }} />);
    await press(`${action}: ${late.action}`);
    const sheet = within(await screen.findByRole("dialog"));
    await userEvent.type(sheet.getByLabelText(field), " Quer varanda");
    await userEvent.click(sheet.getByRole("button", { name: send }));
    const alert = await sheet.findByRole("alert");
    expect(alert).toHaveTextContent(`${message}O que você digitou não foi salvo. Se precisar do texto, copie antes de fechar.`);
    expect(alert.parentElement).toHaveFocus();
    expect((sheet.getByLabelText(field) as HTMLInputElement).value).toMatch(/ ?Quer varanda$/);
    expect(reload).toHaveBeenCalledOnce();
    // Closing asks first: it is the only copy.
    await userEvent.click(sheet.getByRole("button", { name: "Cancelar" }));
    expect(await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeInTheDocument();
  });

  const changedElsewhere = "Este follow-up mudou em outro lugar. Feche, confira e edite de novo.";
  const refuseChanged = () =>
    Promise.reject(
      new ApiError(new Response(null, { status: 409 }), { error: { code: "refused", field: null, message: changedElsewhere } }),
    );

  it.each([
    ["with a change", " Quer varanda", `${changedElsewhere}O que você digitou não foi salvo. Se precisar do texto, copie antes de fechar.`],
    ["without one", "", changedElsewhere],
  ])("does not save over what changed on the other device, and sends what was seen both times: %s", async (_, typed, said) => {
    const reload = vi.fn(async () => {});
    const update = vi.fn<FollowUpSource["update"]>(refuseChanged);
    renderSignedIn(<Example change={{ reload, update }} />);
    await press(`Editar: ${next.action}`);
    const sheet = within(await screen.findByRole("dialog"));
    if (typed) await userEvent.type(sheet.getByLabelText("O que fazer?"), typed);
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sheet.getByRole("alert")).toHaveTextContent(said));
    expect(reload).toHaveBeenCalledOnce();
    expect(sheet.getByLabelText("O que fazer?")).toHaveValue(next.action + typed);
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(update).toHaveBeenCalledTimes(2));
    expect(update.mock.calls[1]?.[2]).toEqual(update.mock.calls[0]?.[2]);
    expect(update.mock.calls[0]?.[2]).toMatchObject({ action: next.action, due_time: "14:00" });
  });

  it("does not hand over what changed on the other device", async () => {
    const reload = vi.fn(async () => {});
    renderSignedIn(<Example change={{ reload, update: refuseChanged }} handOver />);
    await press(new RegExp(`^Passar.*: ${late.action}`));
    const sheet = within(await screen.findByRole("dialog"));
    await userEvent.click(await sheet.findByRole("radio", { name: /Ana Exemplo/ }));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await sheet.findByRole("alert")).toHaveTextContent(changedElsewhere);
    expect(reload).toHaveBeenCalledOnce();
  });

  it.each([
    ["Concluir", "Concluir follow-up", "Concluir", false],
    ["Editar", "Editar follow-up", "Salvar", true],
    ["Passar", "Passar follow-up", "Salvar", true],
  ])("says that %s failed after being discarded", async (action, title, send, asks) => {
    const unconfirmed =
      action === "Concluir" ? "Não deu para confirmar se o follow-up foi concluído. Confira na lista antes de repetir." : undefined;
    const { held, release } = heldRequest();
    const fail = () => held.then(() => Promise.reject(new Error("rede")));
    renderSignedIn(<Example change={{ complete: fail, update: fail }} handOver />);
    await press(new RegExp(`^${action}.*: ${late.action}`));
    const sheet = await screen.findByRole("dialog");
    if (action === "Editar") await userEvent.type(within(sheet).getByLabelText("O que fazer?"), " baixa");
    if (action === "Passar") await userEvent.click(await within(sheet).findByRole("radio", { name: /Ana Exemplo/ }));
    await expectFailureAfterDiscarding(sheet, { send, asks, title, release, unconfirmed });
  });

  it.each([
    ["no answer", new TypeError("Failed to fetch")],
    ["an error of the server", refusal(503)],
  ])("says that a discarded new one may have been saved, and reads the list again (%s)", async (_, error) => {
    const { held, release } = heldRequest();
    const reload = vi.fn(async () => {});
    renderSignedIn(<Example change={{ reload, create: () => held.then(() => Promise.reject(error)) }} fixed={{ contact: bia }} />);
    const sheet = await fillNew();
    const unconfirmed = "Não deu para confirmar se foi salvo. Confira antes de registrar de novo.";
    await expectFailureAfterDiscarding(sheet, { title: "Novo follow-up", release, unconfirmed });
    expect(reload).toHaveBeenCalledOnce();
  });

  it("says with the form in sight that a new one may have been saved", async () => {
    const create = vi.fn<FollowUpSource["create"]>(() => Promise.reject(refusal(503)));
    renderSignedIn(<Example change={{ create }} fixed={{ contact: bia }} />);
    const sheet = await fillNew();
    await press("Salvar");
    expect(await within(sheet).findByRole("alert")).toHaveTextContent(
      /^Não deu para confirmar se foi salvo\. Toque de novo em Salvar, sem mudar nada: não vai repetir\.$/,
    );
    await press("Salvar");
    await waitFor(() => expect(create).toHaveBeenCalledTimes(2));
    const [[, first], [, second]] = create.mock.calls;
    expect(first).toEqual(expect.any(String));
    expect(second).toBe(first);
  });

  it("gives the reason when a discarded new one was refused", async () => {
    const { held, release } = heldRequest();
    const reload = vi.fn(async () => {});
    const create = () => held.then(() => Promise.reject(refusal(422, "due_on", "Escolha outra data.")));
    const notice = vi.spyOn(toast, "error");
    renderSignedIn(<Example change={{ reload, create }} fixed={{ contact: bia }} />);
    await fillNew();
    await press("Salvar");
    await userEvent.keyboard("{Escape}");
    await press("Descartar");
    await closed();
    release();
    await waitFor(() =>
      expect(notice).toHaveBeenCalledExactlyOnceWith("Escolha outra data.", {
        description: "O envio de “Novo follow-up” falhou depois que você fechou.",
      }),
    );
    expect(reload).not.toHaveBeenCalled();
    notice.mockRestore();
  });

  it("stays open when the network fails", async () => {
    renderSignedIn(<Example change={{ complete: () => Promise.reject(new Error("rede")) }} />);
    await press(`Concluir: ${late.action}`);
    await screen.findByRole("dialog");
    await press("Concluir");
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Não deu para confirmar se o follow-up foi concluído. Verifique sua conexão e toque de novo em Concluir, sem mudar nada: não vai repetir.",
    );
    expect(screen.getByText(late.action, { selector: "li p" })).toBeInTheDocument();
  });
});
