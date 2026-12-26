import { onlineManager } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { useRef } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { loseNetworkIn } from "@/test/network-gone";
import { server } from "@/test/server";
import type { Property } from "../api/use-property";
import type { SideRequest } from "../api/use-side-requests";
import { ChangeSide } from "./change-side";

const { push } = vi.hoisted(() => ({ push: vi.fn() }));
vi.mock("next/navigation", async (original) => ({ ...(await original<object>()), useRouter: () => ({ push }) }));

type Listing = NonNullable<Property["listing"]>;

const at = "*/api/properties/imovel/side-requests";
const captor = ["customer:read", "customer:document", "property:read", "property:write"];
const manager = [...captor, "property:manage"];
const listing: Listing = {
  belongs_to: "agency",
  captor: { name: "Bia Inventada" },
  is_captor: false,
  sees_everything: true,
  can_edit: true,
  can_change_captor: true,
};
const pedido: SideRequest = {
  id: "pedido",
  property: { id: "imovel", code: "IM-0042", title: "Casa inventada" },
  belongs_to: "captor",
  captor: { name: "Bia Inventada" },
  requested_by: { name: "Bia Inventada" },
  answered_by: null,
  status: "open",
  created_at: "2026-12-24T15:00:00Z",
  answered_at: null,
  can_answer: false,
  can_cancel: false,
};
const rule =
  "Só dá para passar o imóvel a Bia Inventada se Bia Inventada trouxe os proprietários, quem assinou a autorização e as pessoas das locações, também das que já terminaram.";
const refuse = (status: number, code: string, message: string) =>
  HttpResponse.json({ error: { code, field: null, message } }, { status });

let request: SideRequest | undefined;
let sent: { path: string; body: string }[];
let asked: string[];
let answer: () => Response;

function Page({ of }: { of: Partial<Listing> }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <>
      <h2 ref={headingRef} tabIndex={-1}>
        Captação
      </h2>
      <ChangeSide property={{ id: "imovel", version: 3, listing: { ...listing, ...of } }} headingRef={headingRef} />
      <Toaster />
    </>
  );
}
const show = (of: Partial<Listing> = {}, permissions = manager) => renderSignedIn(<Page of={of} />, permissions, "agency", true);
const ask = async (name: string | RegExp) => {
  await userEvent.click(await screen.findByRole("button", { name }));
  return screen.findByRole("alertdialog");
};
const press = (dialog: HTMLElement, name: string) => userEvent.click(within(dialog).getByRole("button", { name }));

beforeEach(() => {
  request = undefined;
  sent = [];
  asked = [];
  answer = () => HttpResponse.json({ data: pedido });
  server.use(
    http.get("*/api/properties/side-requests", ({ request: { url } }) => {
      asked.push(new URL(url).search);
      return HttpResponse.json({ data: request ? [request] : [], meta: { page: 1, per_page: 1, total: request ? 1 : 0 } });
    }),
    http.post(at, async ({ request }) => {
      sent.push({ path: "side-requests", body: await request.text() });
      return answer();
    }),
    http.post(`${at}/pedido/:action`, async ({ params, request }) => {
      sent.push({ path: `side-requests/pedido/${String(params.action)}`, body: await request.text() });
      return answer();
    }),
  );
});
afterEach(() => {
  toast.dismiss();
});

describe("changing whose the property is", () => {
  it.each<[string, Partial<Listing>, string[], string, string, boolean]>([
    ["a manager, to the captor", {}, manager, "Bia Inventada", "O imóvel passa a ser de Bia Inventada e vai junto se sair da imobiliária. A equipe deixa de ver.", true],
    ["the captor, to themselves", { is_captor: true }, captor, "Bia Inventada", "O imóvel passa a ser seu e vai com você se sair. A equipe deixa de ver.", true],
    ["a manager, to the agency", { belongs_to: "captor" }, manager, "a imobiliária", "A equipe passa a ver o imóvel. Bia Inventada continua como captador. Se sair, o imóvel fica.", false],
    ["the captor, to the agency", { belongs_to: "captor", is_captor: true }, captor, "a imobiliária", "A equipe passa a ver o imóvel, sem o proprietário e o endereço exato. Você continua como captador. Se sair, o imóvel fica na imobiliária.", false],
  ])("says to %s what changes, with the fixed rule only for the captor's side", async (_, of, permissions, to, effect, hasRule) => {
    show(of, permissions);
    const dialog = await ask(/^Pedir mudança/);
    expect(within(dialog).getByRole("heading")).toHaveTextContent(`Pedir para passar o imóvel para ${to}?`);
    expect(dialog).toHaveAccessibleDescription(expect.stringContaining(effect));
    expect(dialog.textContent?.includes(rule)).toBe(hasRule);
    expect(dialog).toHaveTextContent("Confira se a autorização assinada diz o mesmo. Esta mudança não muda o documento.");
    expect(asked[0]).toBe("?property_id=imovel&status=open&per_page=1");
    expect(sent).toEqual([]);
  });

  it("asks for the other side once, and goes to the request that is open now", async () => {
    show();
    answer = () => {
      request = { ...pedido, requested_by: { name: "Ana Exemplo" }, can_cancel: true };
      return HttpResponse.json({ data: request }, { status: 201 });
    };
    await press(await ask(/^Pedir mudança/), "Enviar pedido");
    expect(await screen.findByText("Pedido enviado.")).toBeInTheDocument();
    const title = await screen.findByRole("heading", { name: "Pedido para passar o imóvel para Bia Inventada, como captador" });
    await waitFor(() => expect(title).toHaveFocus());
    expect(screen.getByRole("note")).toHaveTextContent("Ana Exemplo pediu em 24/12/2026.");
    expect(screen.getByRole("note")).toHaveTextContent("Esperando a resposta de Bia Inventada. Nada muda até lá.");
    expect(sent).toEqual([{ path: "side-requests", body: '{"belongs_to":"captor"}' }]);
    expect(screen.queryByRole("button", { name: /^Pedir mudança/ })).not.toBeInTheDocument();
  });

  it("shows the refusal as the API says it, without a reason, also when accepting", async () => {
    request = { ...pedido, can_answer: true };
    show();
    const message = "Este imóvel não pode mudar de lado agora. Fale com o titular ou um administrador.";
    answer = () => refuse(409, "refused", message);
    const dialog = await ask("Aceitar");
    expect(dialog).toHaveTextContent(rule);
    await press(dialog, "Aceitar pedido");
    const alert = await screen.findByText(message);
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    expect(sent.map(({ path }) => path)).toEqual(["side-requests/pedido/accept"]);
    expect(screen.getByRole("button", { name: "Aceitar" })).toBeInTheDocument();
  });

  it.each([
    ["Aceitar", "Aceitar pedido", "accept", "Pedido aceito."],
    ["Recusar", "Recusar pedido", "refuse", "Pedido recusado."],
    ["Cancelar pedido", "Cancelar pedido", "cancel", "Pedido cancelado."],
  ])("%s ends the request, and leaves the focus in the section", async (button, confirm, path, done) => {
    request = { ...pedido, can_answer: true, can_cancel: true };
    show();
    answer = () => {
      request = undefined;
      return HttpResponse.json({ data: pedido });
    };
    await press(await ask(button), confirm);
    expect(await screen.findByText(done)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("note")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { name: "Captação" })).toHaveFocus());
    expect(sent.map((one) => one.path)).toEqual([`side-requests/pedido/${path}`]);
  });

  it("asks to look again when the property changed", async () => {
    show();
    answer = () => refuse(409, "conflict", "Changed");
    await press(await ask(/^Pedir mudança/), "Enviar pedido");
    expect(await screen.findByText("O imóvel mudou. Confira e tente de novo.")).toBeInTheDocument();
  });

  it.each<[string | RegExp, string, string, Partial<SideRequest>]>([
    [/^Pedir mudança/, "Enviar pedido", "enviado", {}],
    ["Aceitar", "Aceitar pedido", "aceito", { can_answer: true }],
    ["Recusar", "Recusar pedido", "recusado", { can_answer: true }],
    ["Cancelar pedido", "Cancelar pedido", "cancelado", { can_cancel: true }],
  ])("after a lost answer to %s, reads again and says where to check", async (button, confirm, done, can) => {
    if (done !== "enviado") request = { ...pedido, ...can };
    show();
    answer = () => {
      request = done === "enviado" ? { ...pedido, can_cancel: true } : undefined;
      return refuse(502, "internal", "x");
    };
    await press(await ask(button), confirm);
    const alert = await screen.findByText(
      `Não deu para confirmar se o pedido foi ${done}. Confira em Captação antes de repetir.`,
    );
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    if (done === "enviado") expect(screen.getByRole("button", { name: "Cancelar pedido" })).toBeInTheDocument();
    else expect(screen.queryByRole("note")).not.toBeInTheDocument();
  });

  it.each([
    ["lost", () => HttpResponse.error(), "Não deu para confirmar se o pedido foi enviado. Confira em Captação antes de repetir.", false],
    ["a refusal", () => refuse(409, "refused", "Agora não."), "Agora não.", true],
  ])("says to who left the page that the answer came late only when it did: %s", async (_, reply, said, isLate) => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(http.post(at, () => held.then(reply)));
    const { rerender } = show();
    await press(await ask(/^Pedir mudança/), "Enviar pedido");
    await screen.findByRole("button", { name: /^Enviando…/ });
    rerender(<Toaster />);
    release();
    expect(await screen.findByText(said)).toBeInTheDocument();
    expect(screen.queryAllByText(/chegou depois que você saiu da página/)).toHaveLength(isLate ? 1 : 0);
    expect(screen.getByText(/É de um imóvel que você abriu antes\. Veja qual em “Abrir ficha”\.$/)).toBeInTheDocument();
    await userEvent.click(screen.getByText("Abrir ficha"));
    expect(push).toHaveBeenCalledWith("/imoveis/imovel");
  });

  it("says that the answer was lost without waiting for the network to come back", async () => {
    request = { ...pedido, can_answer: true };
    const { client } = show();
    const dialog = await ask("Recusar");
    loseNetworkIn(client, "*/api/properties/side-requests");
    answer = () => HttpResponse.error();
    await press(dialog, "Recusar pedido");
    expect(await screen.findByText(/^Não deu para confirmar se o pedido foi recusado\./)).toBeInTheDocument();
    expect(onlineManager.isOnline()).toBe(false);
    expect(screen.getByRole("button", { name: "Recusar" })).toHaveAttribute("aria-disabled", "false");
  });

  it("says that the answer was lost also when the property is not given any more", async () => {
    request = { ...pedido, can_answer: true };
    const { client } = show();
    const queryKey = ["properties", "record", "imovel"];
    const gone = new ApiError(new Response(null, { status: 404 }), { error: { code: "not_found", field: null, message: "x" } });
    let isGone = false;
    const queryFn = () => (isGone ? Promise.reject(gone) : Promise.resolve("ficha"));
    await client.fetchQuery({ queryKey, queryFn, retry: false });
    answer = () => {
      isGone = true;
      return refuse(502, "internal", "x");
    };
    await press(await ask("Aceitar"), "Aceitar pedido");
    const said = "Não deu para confirmar se o pedido foi aceito. Seu acesso a este imóvel mudou.";
    expect(await screen.findByText(said)).toBeInTheDocument();
    expect(screen.queryByText("Abrir ficha")).not.toBeInTheDocument();
  });

  it("does not ask about a property that waits for a departure", async () => {
    show({ can_edit: false });
    await waitFor(() => expect(asked).toHaveLength(1));
    await act(async () => {});
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("says that there is already a request when somebody asks with the question open", async () => {
    const { client } = show();
    await ask(/^Pedir mudança/);
    request = { ...pedido, can_answer: true };
    await act(() => client.refetchQueries({ queryKey: ["properties", "side-requests"] }));
    const alert = await screen.findByText("Já existe um pedido aberto para este imóvel.");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    expect(sent).toEqual([]);
  });

  it("speaks to the titular who is the captor without a departure nor another titular", async () => {
    const asTitular = (client: ReturnType<typeof show>["client"]) =>
      act(() => {
        client.setQueryData<components["schemas"]["CurrentUserDto"]>(currentUserKey, (user) => user && { ...user, workspace: { ...user.workspace!, role: "owner" } });
      });
    const first = show({ is_captor: true });
    await asTitular(first.client);
    const dialog = await ask(/^Pedir mudança/);
    expect(dialog).toHaveTextContent("O imóvel passa a ser seu, dentro desta imobiliária. A equipe deixa de ver.");
    expect(dialog).not.toHaveTextContent("se sair");
    first.unmount();
    request = { ...pedido, can_cancel: true };
    await asTitular(show({ is_captor: true }).client);
    expect(await screen.findByText("Esperando a resposta de um administrador. Nada muda até lá.")).toBeInTheDocument();
  });

  it("closes the question and says so when somebody else ended the request", async () => {
    request = { ...pedido, can_answer: true };
    const { client } = show();
    await ask("Aceitar");
    request = undefined;
    await act(() => client.refetchQueries({ queryKey: ["properties", "side-requests"] }));
    const alert = await screen.findByText("Este pedido não vale mais.");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    expect(sent).toEqual([]);
  });

  it("waits for another administrator when the captor asked", async () => {
    request = { ...pedido, can_cancel: true };
    show({ is_captor: true }, captor);
    expect(await screen.findByRole("note")).toHaveTextContent("Esperando a resposta de outro administrador ou do titular.");
  });

  it("says nothing of who left", async () => {
    request = { ...pedido, requested_by: null };
    show();
    expect(await screen.findByRole("note")).toHaveTextContent("Pedido em 24/12/2026.");
  });

  it.each<[string, Partial<Listing>, string[]]>([
    ["a colleague, who reads the overview", { sees_everything: false }, captor],
    ["who does not write in Imóveis", {}, manager.filter((one) => one !== "property:write")],
  ])("asks for nothing and shows nothing to %s", async (_, of, permissions) => {
    show(of, permissions);
    await act(async () => {});
    expect(asked).toEqual([]);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("offers nothing without a captor, nor when the API does not have the route", async () => {
    const none = show({ captor: null });
    await waitFor(() => expect(asked).toHaveLength(1));
    await act(async () => {});
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    none.unmount();
    server.use(http.get("*/api/properties/side-requests", () => refuse(404, "not_found", "Não encontrado")));
    show();
    await act(async () => {});
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.queryByText(/Não foi possível/)).not.toBeInTheDocument();
  });
});
