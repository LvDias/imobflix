import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { HomePage } from "@/features/home/components/home-page";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { heldRequest } from "@/test/late-failure";
import { server } from "@/test/server";
import { BirthdaysBlock, FirstCustomer, StoppedDealsBlock, TodayBlock } from "./home-blocks";
import { ana, birthday, followUp, pageOf, serveFollowUps, stoppedDeal } from "./test-support";

const permission = "customer:read";
const entries = [
  { id: "today", permission, block: <TodayBlock /> },
  { id: "stopped-deals", permission, block: <StoppedDealsBlock /> },
  { id: "birthdays", permission, block: <BirthdaysBlock /> },
];
const open = (permissions = [permission]) =>
  renderSignedIn(<HomePage entries={entries} start={<FirstCustomer />} />, permissions);

let contacts: { id: string }[];

describe("Início", () => {
  beforeEach(() => {
    vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
    contacts = [{ id: "bia" }];
    serveMembers([member(ana, "Ana Exemplo", true)]);
    serveFollowUps(() => [followUp("ontem", -1), followUp("hoje", 0), followUp("amanha", 1)]);
    server.use(
      http.get("*/api/contacts", ({ request }) => pageOf(request, contacts)),
      http.get("*/api/contacts/birthdays", ({ request }) => pageOf(request, [birthday("a", 0), birthday("b", 1)])),
      http.get("*/api/stages", () => HttpResponse.json({ data: [{ id: "visita", kind: "open", name: "Visita" }] })),
      http.get("*/api/deals", ({ request }) => {
        const query = new URL(request.url).searchParams;
        expect([query.get("stopped"), query.get("sort")]).toEqual(["true", "longest_stopped"]);
        return pageOf(request, Array.from({ length: 7 }, (_, index) => stoppedDeal(String(index), 20 - index)));
      }),
    );
  });

  it("shows each block with its number and link", async () => {
    open();
    const today = await screen.findByRole("region", { name: "Para hoje (2)" });
    expect(within(today).getAllByRole("listitem")).toHaveLength(2);
    expect(within(today).getByText("Atrasado")).toBeInTheDocument();
    expect(within(today).getByRole("link", { name: "Ver agenda" })).toHaveAttribute("href", "/agenda");
    const stopped = await screen.findByRole("region", { name: "Negócios parados (7)" });
    expect(within(stopped).getAllByRole("listitem")[0]).toHaveTextContent("Cliente 0Casa 0VisitaParado há 20 dias");
    expect(within(stopped).getByRole("link", { name: "Casa 0" })).toHaveAttribute("href", "/negocios/0");
    const birthdays = await screen.findByRole("region", { name: "Aniversários de hoje (1)" });
    expect(within(birthdays).getByRole("link", { name: "Cliente a" })).toBeInTheDocument();
    expect(within(birthdays).getByRole("link", { name: "Ver próximos" })).toHaveAttribute(
      "href",
      "/agenda?ver=aniversarios",
    );
    expect(screen.queryByText("Comece pelo primeiro cliente")).not.toBeInTheDocument();
  });

  it("names the customer in the link of a deal without a property", async () => {
    server.use(
      http.get("*/api/deals", ({ request }) => pageOf(request, [{ ...stoppedDeal("0", 9), property_title: null }])),
    );
    open();
    expect(await screen.findByRole("link", { name: "Negócio de Cliente 0" })).toHaveAttribute("href", "/negocios/0");
  });

  it("shows more stopped deals and moves the focus to the first new one", async () => {
    open();
    const stopped = await screen.findByRole("region", { name: "Negócios parados (7)" });
    expect(within(stopped).getAllByRole("listitem")).toHaveLength(5);
    await userEvent.click(within(stopped).getByRole("button", { name: "Mostrar mais" }));
    await waitFor(() => expect(within(stopped).getAllByRole("listitem")[5]).toHaveFocus());
    expect(within(stopped).getAllByRole("listitem")).toHaveLength(7);
  });

  it("keeps the other blocks when one fails", async () => {
    let fails = true;
    server.use(
      http.get("*/api/stages", () =>
        fails
          ? HttpResponse.json({}, { status: 500 })
          : HttpResponse.json({ data: [{ id: "visita", kind: "open", name: "Visita" }] }),
      ),
    );
    open();
    expect(await screen.findByRole("alert")).toHaveTextContent("Não foi possível carregar.");
    expect(await screen.findByRole("region", { name: "Para hoje (2)" })).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: "Aniversários de hoje (1)" })).toBeInTheDocument();
    fails = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findByRole("region", { name: "Negócios parados (7)" })).toBeInTheDocument();
  });

  it("invites who has no customer yet", async () => {
    contacts = [];
    serveFollowUps(() => []);
    server.use(
      http.get("*/api/contacts/birthdays", ({ request }) => pageOf(request, [])),
      http.get("*/api/deals", ({ request }) => pageOf(request, [])),
    );
    open([permission, "customer:write"]);
    const start = within(await screen.findByRole("region", { name: "Comece pelo primeiro cliente" }));
    expect(start.getByRole("link", { name: "Novo negócio" })).toHaveAttribute("href", "/negocios?novo=1");
    for (const name of [/^Para hoje/, /^Negócios parados/, /^Aniversários/]) {
      expect(screen.queryByRole("region", { name })).not.toBeInTheDocument();
    }
  });

  it("says that all is done only after knowing that there are customers", async () => {
    serveFollowUps(() => []);
    const { held, release } = heldRequest();
    server.use(http.get("*/api/contacts", ({ request }) => held.then(() => pageOf(request, contacts))));
    open();
    await screen.findByRole("region", { name: "Negócios parados (7)" });
    expect(screen.queryByText("Tudo em dia. Nada para hoje.")).not.toBeInTheDocument();
    release();
    expect(await screen.findByText("Tudo em dia. Nada para hoje.")).toBeInTheDocument();
  });

  it("offers nothing to who cannot register", async () => {
    contacts = [];
    open();
    expect(await screen.findByRole("region", { name: "Nenhum cliente ainda" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Novo negócio" })).not.toBeInTheDocument();
  });

  it("asks for nothing when the role has no block", () => {
    const asked = vi.fn();
    server.events.on("request:start", asked);
    open(["finance:access"]);
    expect(screen.getByText("Disponível em breve")).toBeInTheDocument();
    expect(asked).not.toHaveBeenCalled();
    server.events.removeAllListeners();
  });
});
