import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { useRef } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import type { Property } from "../api/use-property";
import { ChangeCaptor } from "./change-captor";

type Listing = NonNullable<Property["listing"]>;

const at = "*/api/properties/imovel";
const manager = ["customer:read", "customer:document", "property:read", "property:write", "property:manage"];
const listing: Listing = {
  belongs_to: "agency",
  captor: { name: "Bia Inventada" },
  is_captor: false,
  sees_everything: true,
  can_edit: true,
  can_change_captor: true,
};
const refuse = (status: number, code: string, message: string, field: string | null = null) =>
  HttpResponse.json({ error: { code, field, message } }, { status });

let sent: unknown[];
let openRequests: { id: string }[];
let answer: () => Response;

function Page({ of }: { of: Partial<Listing> }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <>
      <h2 ref={headingRef} tabIndex={-1}>
        Captação
      </h2>
      <ChangeCaptor property={{ id: "imovel", version: 3, listing: { ...listing, ...of } }} headingRef={headingRef} />
      <Toaster />
    </>
  );
}

const show = (of: Partial<Listing> = {}, permissions = manager) => renderSignedIn(<Page of={of} />, permissions, "agency", true);
const open = async (name = "Trocar captador") => {
  await userEvent.click(screen.getByRole("button", { name }));
  return screen.findByRole("dialog", { name });
};
const choose = async (sheet: HTMLElement, name: string) => {
  await userEvent.click(await within(sheet).findByRole("radio", { name }));
  await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
};

beforeEach(() => {
  sent = [];
  openRequests = [];
  answer = () => HttpResponse.json({ data: { id: "imovel", version: 4, listing } });
  serveMembers([
    { ...member("ana", "Ana Exemplo", true), role: "owner" },
    member("bia", "Bia Inventada"),
    member("caio", "Caio Teste"),
    { ...member("dora", "Dora Teste"), role: "assistant" },
    { ...member("eva", "Eva Teste"), role: "finance" },
  ]);
  server.use(
    http.get("*/api/properties/side-requests", () =>
      HttpResponse.json({ data: openRequests, meta: { page: 1, per_page: 1, total: openRequests.length } }),
    ),
    http.put(`${at}/captor`, async ({ request }) => {
      sent.push(await request.json());
      return answer();
    }),
  );
});
afterEach(() => {
  toast.dismiss();
});

describe("changing the captor", () => {
  it("offers who can be one, says what changes and sends the choice once", async () => {
    show();
    const sheet = await open();
    await within(sheet).findByRole("radio", { name: "Caio Teste" });
    const names = within(sheet).getAllByRole("radio").map((radio) => (radio as HTMLButtonElement).value);
    expect(names).toEqual(["ana", "bia", "caio"]);
    expect(sheet).toHaveTextContent(
      "O novo captador passa a ver o proprietário e o endereço. Bia Inventada deixa de ver, se não for titular ou administrador.",
    );
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    expect(await within(sheet).findByText("Escolha o novo captador.")).toBeInTheDocument();
    expect(sent).toEqual([]);

    await choose(sheet, "Caio Teste");
    expect(await screen.findByText("Captador alterado.")).toBeInTheDocument();
    expect(sent).toEqual([{ version: 3, member_id: "caio" }]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "Trocar captador" })).toHaveFocus());
  });

  it("does not say that it changed when the choice was the same person", async () => {
    answer = () => HttpResponse.json({ data: { id: "imovel", version: 3, listing } });
    show();
    await choose(await open(), "Bia Inventada");
    expect(await screen.findByText("Esta pessoa já é o captador deste imóvel.")).toBeInTheDocument();
    expect(screen.queryByText("Captador alterado.")).not.toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("shows the refusal of the person in the field, with the sheet still open", async () => {
    const message = "Esta pessoa não pode ser captadora agora. Escolha outra.";
    answer = () => refuse(422, "validation_error", message, "member_id");
    show();
    const sheet = await open();
    await choose(sheet, "Caio Teste");
    expect(await within(sheet).findByText(message)).toBeInTheDocument();
    expect(within(sheet).getByRole("radio", { name: "Caio Teste" })).toBeChecked();
  });

  it("saves over the version read again after a conflict", async () => {
    answer = () => refuse(409, "conflict", "Mudou");
    server.use(http.get(at, () => HttpResponse.json({ data: { id: "imovel", version: 8, listing } })));
    const { client } = show();
    // As the page keeps it.
    client.setQueryDefaults(["properties", "record", "imovel"], {
      queryFn: async () => (await (await fetch("http://localhost/api/properties/imovel")).json()).data,
    });
    client.setQueryData(["properties", "record", "imovel"], { id: "imovel", version: 3, listing });
    const sheet = await open();
    await choose(sheet, "Caio Teste");
    await userEvent.click(await within(sheet).findByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(within(sheet).queryByRole("button", { name: "Recarregar" })).not.toBeInTheDocument());
    answer = () => HttpResponse.json({ data: { id: "imovel", version: 9, listing } });
    await choose(sheet, "Caio Teste");
    expect(await screen.findByText("Captador alterado.")).toBeInTheDocument();
    expect(sent).toEqual([3, 8].map((version) => ({ version, member_id: "caio" })));
  });

  it("says that the open request to change whose it is falls", async () => {
    openRequests = [{ id: "pedido" }];
    show();
    expect(
      await within(await open()).findByText("O pedido aberto para mudar de quem é o imóvel é cancelado."),
    ).toBeInTheDocument();
  });

  it("asks to choose one when there is none, without saying who stops seeing", async () => {
    show({ captor: null });
    const sheet = await open("Escolher captador");
    expect(sheet).toHaveTextContent("O novo captador passa a ver o proprietário e o endereço.");
    expect(sheet).not.toHaveTextContent("deixa de ver");
  });

  it("says why there is no button in a broker's own property", () => {
    show({ belongs_to: "captor", can_change_captor: false });
    expect(screen.getByText("Para trocar o captador, o imóvel precisa passar antes para a imobiliária.")).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it.each<[string, Partial<Listing>, string[]]>([
    ["the captor of the agency's", { is_captor: true, can_change_captor: false }, manager.slice(0, 4)],
    ["the captor of their own", { is_captor: true, belongs_to: "captor", can_change_captor: false }, manager.slice(0, 4)],
    ["a manager, while the API does not take it", { can_change_captor: false }, manager],
  ])("shows nothing to %s", (_, of, permissions) => {
    show(of, permissions);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.queryByText(/captador/)).not.toBeInTheDocument();
  });
});
