import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { Activity } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { server } from "@/test/server";
import { broker, list, refuse, renderSignedIn } from "../../shared/test-support";
import type { Development, FloorPlan, PriceListDetail } from "../api/use-developments";
import { inventado, twoBedrooms } from "../test-support";
import { DevelopmentPage } from "./development-page";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), back: vi.fn(), push: vi.fn() }) }));

const three: FloorPlan = { ...twoBedrooms, id: "0193e0a0-0000-7000-8000-0000000000a3", name: "3 quartos", bedrooms: 3, price: null };
const january: PriceListDetail = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  starts_on: "2027-01-01",
  ends_on: "2027-01-31",
  state: "in_force",
  can_remove: false,
  saved_at: "2026-12-20T15:00:00Z",
  saved_by: { name: "Ana Exemplo" },
  catalog_version: 7,
  prices: [
    {
      floor_plan_id: twoBedrooms.id,
      floor_plan_name: twoBedrooms.name,
      is_floor_plan_removed: false,
      price_cents: 59_600_000,
      down_payment_cents: 6_000_000,
      installment_cents: null,
    },
  ],
};
const february: PriceListDetail = {
  ...january,
  id: "0193e0a0-0000-7000-8000-0000000000b2",
  starts_on: "2027-02-01",
  ends_on: null,
  state: "waiting",
  can_remove: true,
};
const at = `*/api/developments/${inventado.id}`;
let saved: Development;
let lists: PriceListDetail[];
let sent: Record<string, unknown>[];

function open(development: Partial<Development> = {}, permissions = broker) {
  saved = {
    ...inventado,
    catalog_version: 7,
    floor_plans: [twoBedrooms, three],
    price_list: january,
    price_lists_count: lists.length,
    ...development,
  };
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
const press = async (name: string) => userEvent.click(await within(await section()).findByRole("button", { name }));
const plan = (dialog: HTMLElement, name: RegExp) => within(within(dialog).getByRole("group", { name }));
async function retype(field: HTMLElement, text: string) {
  await userEvent.clear(field);
  await userEvent.type(field, text);
}
const saveList = (dialog: HTMLElement) =>
  userEvent.click(within(dialog).getByRole("button", { name: "Salvar tabela" }));

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  sent = [];
  lists = [january];
  server.use(
    http.get("*/api/developments/places", () => HttpResponse.json({ data: [] })),
    http.get("*/api/developers", () => list([])),
    http.get(at, () => HttpResponse.json({ data: saved })),
    http.get(`${at}/photos`, () => HttpResponse.json({ data: [], meta: { version: 1 } })),
    http.get(`${at}/history`, () => list([])),
    http.get(`${at}/price-lists`, () => list(lists)),
    http.get(`${at}/price-lists/:id`, ({ params }) => {
      const found = lists.find(({ id }) => id === params.id);
      return found ? HttpResponse.json({ data: found }) : refuse(404, "Não", null, "not_found");
    }),
    http.get(`${at}/price-lists/:id/changes`, () => list([])),
  );
});

describe("the line of the price list", () => {
  it.each<[string, Partial<Development>, string]>([
    ["with an end", {}, "Tabela de 01/01/2027 a 31/01/2027"],
    ["without an end", { price_list: { ...january, ends_on: null } }, "Tabela de 01/01/2027, sem data para acabar"],
    ["one waiting", { next_price_list: february }, "Nova tabela a partir de 01/02/2027."],
    [
      "only one waiting",
      { price_list: null, next_price_list: february },
      "A primeira tabela vale a partir de 01/02/2027.",
    ],
    ["none", { price_list: null, price_lists_count: 0 }, "Nenhuma tabela de preços."],
    [
      "no floor plan",
      { price_list: null, price_lists_count: 0, floor_plans: [] },
      "Cadastre uma planta para informar os preços.",
    ],
  ])("%s", async (_, development, text) => {
    open(development);
    expect(await within(await section()).findByText(text)).toBeInTheDocument();
    const hasList = Boolean(development.price_list ?? development.next_price_list) || !("price_list" in development);
    expect(screen.queryAllByText(/^Valores cadastrados nesta conta\./)).toHaveLength(hasList ? 1 : 0);
  });

  it("says once, to everybody, that it expired, beside what is done about it", async () => {
    open({ price_list: { ...january, state: "expired" } }, ["property:read"]);
    const notice = await screen.findByText("Tabela vencida em 31/01/2027. Confirme com a construtora.");
    expect(await section()).toContainElement(notice);
    expect(notice.closest('[role="note"]')).toBeVisible();
    // The mark of the price in the header stays: that price is of this list.
    expect(screen.getByText("Tabela vencida")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Nova tabela" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Todas as tabelas (1)" })).toBeInTheDocument();
  });

  it("does not offer a new one while there is no floor plan", async () => {
    open({ price_list: { ...january, state: "expired" }, floor_plans: [] });
    expect(await within(await section()).findByText(/^Tabela vencida em/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Nova tabela" })).not.toBeInTheDocument();
  });
});

describe("a new price list", () => {
  beforeEach(() => {
    server.use(
      http.post(`${at}/price-lists`, async ({ request }) => {
        sent.push((await request.json()) as Record<string, unknown>);
        return HttpResponse.json({ data: { ...february, starts_on: "2027-02-01" } }, { status: 201 });
      }),
    );
  });

  it("starts from the last one, says what changed, and is saved whole", async () => {
    open();
    await press("Nova tabela");
    const dialog = await screen.findByRole("dialog", { name: "Nova tabela" });
    expect(
      await within(dialog).findByText("Os valores vieram da tabela de 01/01/2027. Mude o que mudou."),
    ).toBeInTheDocument();
    const first = within(dialog).getByLabelText("Vale a partir de");
    expect(first).toHaveValue("");
    const price = plan(dialog, /^2 quartos com suíte/).getByLabelText("Preço");
    expect(price).toHaveValue("596.000,00");
    await retype(price, "610000");
    expect(price).toHaveAccessibleDescription("Antes: R$ 596.000,00");
    expect(await within(dialog).findByText("Mudou 1 preço. 1 planta sem preço.")).toBeInTheDocument();
    await saveList(dialog);
    await waitFor(() => expect(first).toHaveFocus());
    expect(within(dialog).getByText("Informe a partir de quando a tabela vale.")).toBeInTheDocument();
    await userEvent.type(first, "2027-02-01");
    await saveList(dialog);
    expect(await screen.findByText("Tabela salva. Ela entra em 01/02/2027.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        action_id: expect.any(String),
        catalog_version: 7,
        starts_on: "2027-02-01",
        ends_on: null,
        prices: [
          {
            floor_plan_id: twoBedrooms.id,
            price_cents: 61_000_000,
            down_payment_cents: 6_000_000,
            installment_cents: null,
          },
          { floor_plan_id: three.id, price_cents: null, down_payment_cents: null, installment_cents: null },
        ],
      },
    ]);
    await waitFor(() => expect(screen.getByRole("button", { name: "Corrigir tabela" })).toHaveFocus());
  });

  it("is saved only on the button, never with Enter in a field", async () => {
    open();
    await press("Nova tabela");
    const dialog = await screen.findByRole("dialog", { name: "Nova tabela" });
    const first = await within(dialog).findByLabelText("Vale a partir de");
    const price = plan(dialog, /^3 quartos/).getByLabelText("Preço");
    await userEvent.type(price, "800000{Enter}");
    // Trying to save would take the focus to the empty date.
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(within(dialog).queryByText("Informe a partir de quando a tabela vale.")).not.toBeInTheDocument();
    expect(price).toHaveFocus();
    await userEvent.type(first, "2027-02-01");
    within(dialog).getByRole("button", { name: "Salvar tabela" }).focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(sent).toHaveLength(1));
  });

  it("keeps what was typed when the person leaves the page and comes back", async () => {
    saved = { ...inventado, floor_plans: [twoBedrooms, three], price_list: january, price_lists_count: 1 };
    const page = (mode: "visible" | "hidden") => (
      <Activity mode={mode}>
        <DevelopmentPage id={inventado.id} />
      </Activity>
    );
    const { rerender } = renderSignedIn(page("visible"), broker, true, true);
    await press("Nova tabela");
    const field = async () =>
      plan(await screen.findByRole("dialog", { name: "Nova tabela" }), /^3 quartos/).getByLabelText("Preço");
    await screen.findByRole("group", { name: /^3 quartos/ });
    await userEvent.type(await field(), "800000");
    rerender(page("hidden"));
    await new Promise((resolve) => setTimeout(resolve, 20));
    rerender(page("visible"));
    expect(await field()).toHaveValue("800.000,00");
  });

  it("comes from the one that waits, when there is one", async () => {
    lists = [february, january];
    open({ next_price_list: february });
    await press("Nova tabela");
    expect(
      await screen.findByText("Os valores vieram da tabela que começa em 01/02/2027. Mude o que mudou."),
    ).toBeInTheDocument();
  });

  it("shows in its field what the API refuses", async () => {
    const message = "Já existe uma tabela que começa em 01/02/2027. Corrija aquela.";
    let field = "starts_on";
    server.use(http.post(`${at}/price-lists`, () => refuse(422, message, field, "validation_error")));
    open();
    await press("Nova tabela");
    const dialog = await screen.findByRole("dialog", { name: "Nova tabela" });
    const first = await within(dialog).findByLabelText("Vale a partir de");
    await userEvent.type(first, "2027-02-01");
    await saveList(dialog);
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    await waitFor(() => expect(first).toHaveFocus());
    field = "prices[0].down_payment_cents";
    await saveList(dialog);
    await waitFor(() => expect(plan(dialog, /^2 quartos/).getByLabelText("Entrada (opcional)")).toHaveFocus());
  });

  it("keeps what was typed after a conflict, with the new floor plan and the new version", async () => {
    server.use(http.post(`${at}/price-lists`, () => refuse(409, "Conflito", null, "conflict"), { once: true }));
    open();
    await press("Nova tabela");
    const dialog = await screen.findByRole("dialog", { name: "Nova tabela" });
    const first = await within(dialog).findByLabelText("Vale a partir de");
    await userEvent.type(first, "2027-02-01");
    await retype(plan(dialog, /^2 quartos/).getByLabelText("Preço"), "610000");
    await saveList(dialog);
    const reload = await within(dialog).findByRole("button", { name: "Recarregar" });
    expect(reload).toHaveAccessibleDescription("O que você digitou continua aqui.");
    const four = { ...three, id: "0193e0a0-0000-7000-8000-0000000000a4", name: "4 quartos", bedrooms: 4 };
    saved = { ...saved, catalog_version: 8, floor_plans: [twoBedrooms, three, four] };
    lists = [{ ...january, catalog_version: 8, prices: [{ ...january.prices[0], down_payment_cents: 7_000_000 }] }];
    await userEvent.click(reload);
    expect(await within(dialog).findByRole("group", { name: /^4 quartos/ })).toBeInTheDocument();
    await waitFor(() => expect(first).toHaveFocus());
    expect(first).toHaveValue("2027-02-01");
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
    expect(plan(dialog, /^2 quartos/).getByLabelText("Preço")).toHaveValue("610.000,00");
    expect(plan(dialog, /^2 quartos/).getByLabelText("Entrada (opcional)")).toHaveValue("70.000,00");
    await saveList(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ catalog_version: 8, starts_on: "2027-02-01" });
    expect(sent[0].prices).toHaveLength(3);
  });
});

it("corrects the one in force from the floor plan without a price", async () => {
  server.use(
    http.put(`${at}/price-lists/${january.id}`, async ({ request }) => {
      sent.push((await request.json()) as Record<string, unknown>);
      return HttpResponse.json({ data: january });
    }),
  );
  open();
  await press("Informar preço 3 quartos");
  const dialog = await screen.findByRole("dialog", { name: "Corrigir tabela" });
  const price = await waitFor(() => plan(dialog, /^3 quartos/).getByLabelText("Preço"));
  await waitFor(() => expect(price).toHaveFocus());
  expect(within(dialog).getByLabelText("Vale até (opcional)")).toHaveValue("2027-01-31");
  await userEvent.type(price, "800000");
  await userEvent.clear(plan(dialog, /^2 quartos/).getByLabelText("Entrada (opcional)"));
  await userEvent.clear(plan(dialog, /^2 quartos/).getByLabelText("Preço"));
  expect(within(dialog).getByText("Esta planta fica sem preço nesta tabela.")).toBeInTheDocument();
  await saveList(dialog);
  expect(await screen.findByText("Tabela salva. Vale desde 01/01/2027.")).toBeInTheDocument();
  expect(sent[0]).not.toHaveProperty("action_id");
  expect(sent[0].prices).toEqual([
    { floor_plan_id: twoBedrooms.id, price_cents: null, down_payment_cents: null, installment_cents: null },
    { floor_plan_id: three.id, price_cents: 80_000_000, down_payment_cents: null, installment_cents: null },
  ]);
});

describe("every price list", () => {
  it("shows the prices and the changes of each one", async () => {
    server.use(
      http.get(`${at}/price-lists/:id/changes`, () =>
        list([
          {
            changed_at: "2026-12-21T15:00:00Z",
            floor_plan_name: twoBedrooms.name,
            from: { price_cents: 59_000_000, down_payment_cents: 6_000_000 },
            to: { price_cents: 59_600_000, down_payment_cents: 6_000_000 },
          },
        ]),
      ),
    );
    lists = [{ ...january, prices: [{ ...january.prices[0], is_floor_plan_removed: true }] }];
    open({}, ["property:read"]);
    await press("Todas as tabelas (1)");
    const sheet = await screen.findByRole("dialog", { name: "Todas as tabelas" });
    expect(await within(sheet).findByText("Em vigor")).toBeInTheDocument();
    expect(within(sheet).queryByRole("button", { name: /Corrigir|Remover/ })).not.toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("button", { name: "Preços da tabela de 01/01/2027" }));
    expect(await within(sheet).findByText(/\(planta removida\): R\$ 596\.000,00/)).toBeInTheDocument();
    expect(await within(sheet).findByRole("heading", { name: "Alterações" })).toBeInTheDocument();
    expect(sheet).toHaveTextContent("2 quartos com suíte: de R$ 590.000,00 → para R$ 596.000,00");
    expect(sheet).not.toHaveTextContent("Entrada: de");
  });

  it("removes only one that did not start, and goes to the next", async () => {
    server.use(
      http.delete(`${at}/price-lists/${february.id}`, ({ request }) => {
        expect(new URL(request.url).searchParams.get("catalog_version")).toBe("7");
        lists = [january];
        return new HttpResponse(null, { status: 204 });
      }),
    );
    const correctedAfterItStarted = { ...february, id: `${february.id.slice(0, -1)}3`, starts_on: "2027-03-01", can_remove: false };
    lists = [correctedAfterItStarted, february, january];
    open({ next_price_list: february });
    await press("Todas as tabelas (3)");
    const sheet = await screen.findByRole("dialog", { name: "Todas as tabelas" });
    await userEvent.click(await within(sheet).findByRole("button", { name: "Remover da tabela de 01/02/2027" }));
    const question = await screen.findByRole("alertdialog", { name: "Remover a tabela de 01/02/2027?" });
    expect(question).toHaveTextContent("Ela ainda não começou. A atual continua.");
    expect(within(sheet).queryByRole("button", { name: /^Remover da tabela de 01\/0[13]/ })).not.toBeInTheDocument();
    await userEvent.click(within(question).getByRole("button", { name: "Remover" }));
    expect(await screen.findByText("Tabela removida.")).toBeInTheDocument();
    await waitFor(() => expect(within(sheet).getByRole("listitem")).toHaveFocus());
  });

  // The first may reach the server after its answer was given up, and be what refuses the second.
  it("says that a list may have been removed after a lost answer, also when the next try is refused", async () => {
    let answers = 0;
    server.use(
      http.delete(`${at}/price-lists/${february.id}`, () => {
        answers += 1;
        return answers === 1 ? HttpResponse.error() : refuse(409, "Conflito", null, "conflict");
      }),
    );
    lists = [february];
    open({ price_list: null, next_price_list: february });
    await press("Ver a tabela de 01/02/2027");
    const sheet = await screen.findByRole("dialog", { name: "Todas as tabelas" });
    for (const times of [1, 2]) {
      const remove = await within(sheet).findByRole("button", { name: "Remover da tabela de 01/02/2027" });
      await waitFor(() => expect(remove).toHaveAttribute("aria-disabled", "false"));
      await userEvent.click(remove);
      await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover" }));
      await waitFor(() => expect(answers).toBe(times));
      expect(await screen.findByText(/^Não deu para confirmar se a tabela de 01\/02\/2027 foi removida\./)).toBeInTheDocument();
      await waitFor(() => expect(screen.queryByRole("button", { name: /^Removendo/ })).not.toBeInTheDocument());
    }
    expect(screen.queryByText(/não foi salva|Não foi possível/)).not.toBeInTheDocument();
  });

  it("keeps the sheet open when the last one leaves, with the focus on its title, and then on the section", async () => {
    server.use(
      http.delete(`${at}/price-lists/${february.id}`, () => {
        lists = [];
        saved = { ...saved, next_price_list: null, price_lists_count: 0 };
        return new HttpResponse(null, { status: 204 });
      }),
    );
    lists = [february];
    open({ price_list: null, next_price_list: february });
    await press("Ver a tabela de 01/02/2027");
    const sheet = await screen.findByRole("dialog", { name: "Todas as tabelas" });
    await userEvent.click(await within(sheet).findByRole("button", { name: "Remover da tabela de 01/02/2027" }));
    const question = await screen.findByRole("alertdialog", { name: "Remover a tabela de 01/02/2027?" });
    await userEvent.click(within(question).getByRole("button", { name: "Remover" }));
    expect(await within(sheet).findByText("Nenhuma tabela de preços.")).toBeInTheDocument();
    await waitFor(() => expect(within(sheet).getByRole("heading", { name: "Todas as tabelas" })).toHaveFocus());
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Plantas e preços" })).toHaveFocus());
  });
});
