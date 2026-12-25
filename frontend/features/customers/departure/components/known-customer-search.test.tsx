import { Activity } from "react";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { freezePage } from "@/components/shared/freeze-page";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import { MyDeparturePage } from "./my-departure-page";

const number = "529.982.247-25";
const sentText = "Pedido enviado à imobiliária. Este pedido é só para a imobiliária. Se os dados deste cliente vierem para a sua conta, apague lá também.";

let found: { contact_id: string; name: string }[];
let sent: { path: string; body: unknown }[];
let refuse: (() => Response) | undefined;
let reads: number;

beforeEach(() => {
  found = [{ contact_id: "bia", name: "Bia I." }];
  sent = [];
  refuse = undefined;
  reads = 0;
  const departure = {
    id: "saida", agency_name: "Imobiliária Exemplo", left_on: "2026-12-20", was_removed: false, hold_days: 90,
    held_deals: 0, commissions_to_answer: 0, without_commission: 0,
  };
  server.use(
    http.get("*/api/departures/:id", () => HttpResponse.json({ data: departure, deals: [], properties: [] })),
    http.get("*/api/departures/:id/requests", () => {
      reads++;
      return HttpResponse.json({ data: [] });
    }),
    http.post("*/api/departures/:id/customers/search", async ({ request, params }) => {
      sent.push({ path: `${params.id}/search`, body: await request.json() });
      return HttpResponse.json({ data: found });
    }),
    http.post("*/api/departures/:id/customers/:contact/requests", async ({ request, params }) => {
      sent.push({ path: `${params.id}/${params.contact}`, body: await request.json() });
      return refuse?.() ?? new HttpResponse(null, { status: 204 });
    }),
  );
});

const page = <MyDeparturePage id="saida" />;
const open = () => renderSignedIn(page, []);
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const field = () => screen.findByLabelText("CPF, CNPJ ou WhatsApp inteiro");
async function openSheet(kind: string) {
  await userEvent.type(await field(), number);
  await press("Procurar");
  await press("Registrar pedido: Bia I.");
  const sheet = within(await screen.findByRole("dialog", { name: "Registrar pedido" }));
  await userEvent.click(sheet.getByRole("radio", { name: kind }));
  return { ...sheet, send: () => userEvent.click(sheet.getByRole("button", { name: "Registrar pedido" })) };
}

describe("the request that who left records for a customer", () => {
  it.each([
    ["Corrigir dados", { kind: "correction", note: "O endereço." }],
    ["Apagar dados", { kind: "erasure" }],
  ])("goes without a password and ends with the same words (%s)", async (kind, body) => {
    const { client } = open();
    const sheet = await openSheet(kind);
    expect(sheet.queryByLabelText("Senha atual")).not.toBeInTheDocument();
    if (kind === "Corrigir dados") await userEvent.type(sheet.getByLabelText("O que corrigir"), "O endereço.");
    await sheet.send();
    const status = await screen.findByText("Pedido enviado à imobiliária.", { exact: false });
    await waitFor(() => expect(status).toHaveFocus());
    expect(status).toHaveTextContent(sentText);
    expect(sent).toEqual([{ path: "saida/search", body: { number } }, { path: "saida/bia", body }]);
    expect(await field()).toHaveValue("");
    expect(screen.queryByText("Bia I.")).not.toBeInTheDocument();
    expect(JSON.stringify(client.getQueryCache().getAll().map(({ queryKey }) => queryKey))).not.toContain("529");
    expect(window.location.href).not.toContain("529");
  });

  it("says what an erasure stops, before it is sent, and nothing of it for a correction", async () => {
    open();
    const sheet = await openSheet("Corrigir dados");
    const notice =
      "Assim que você registrar, mesmo que a imobiliária recuse, o que ainda falta chegar à sua conta dos negócios deste cliente vai sem as anotações e sem os arquivos que não dizem de qual cliente são, porque podem ter dados dele. Não dá para desfazer.";
    const button = sheet.getByRole("button", { name: "Registrar pedido" });
    expect(sheet.queryByText(notice)).not.toBeInTheDocument();
    expect(button).not.toHaveAccessibleDescription();
    await userEvent.click(sheet.getByRole("radio", { name: "Apagar dados" }));
    expect(sheet.getByText(notice)).toBeInTheDocument();
    expect(button).toHaveAccessibleDescription(notice);
    expect(sent).toHaveLength(1);
  });

  it("finds nobody, and does not leave the number in a still copy nor in a hidden page", async () => {
    found = [];
    const at = (mode: "visible" | "hidden") => <Activity mode={mode}>{page}</Activity>;
    const { rerender } = renderSignedIn(at("visible"), []);
    await userEvent.type(await field(), number);
    await press("Procurar");
    expect(await screen.findByText("Nenhum cliente seu tem este número.")).toBeInTheDocument();
    for (const copy of freezePage().copies) {
      for (const input of copy.querySelectorAll("input")) expect(input.value).toBe("");
    }
    rerender(at("hidden"));
    rerender(at("visible"));
    expect(await field()).toHaveValue("");
    expect(screen.queryByText("Nenhum cliente seu tem este número.")).not.toBeInTheDocument();
  });

  it("shows why it was refused and reads the requests of this page again", async () => {
    open();
    const sheet = await openSheet("Apagar dados");
    const before = reads;
    const message = "Já existe um pedido para apagar este cliente nesta página. Responda a ele.";
    refuse = () => HttpResponse.json({ error: { code: "refused", field: null, message } }, { status: 409 });
    await sheet.send();
    expect(await sheet.findByText(message)).toBeInTheDocument();
    await waitFor(() => expect(reads).toBeGreaterThan(before));
    refuse = () => HttpResponse.error() as Response;
    await sheet.send();
    const unsure = "Não deu para confirmar se o pedido foi enviado. Pode enviar de novo: o pedido não se repete.";
    expect(await sheet.findByText(unsure)).toBeInTheDocument();
    // What a page that takes the sheet away says: the same, and never "Confira antes de repetir.".
    expect(document.querySelector("[data-unconfirmed]")).toHaveAttribute("data-unconfirmed", unsure);
  });
});
