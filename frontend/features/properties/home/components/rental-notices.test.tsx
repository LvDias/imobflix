import { onlineManager } from "@tanstack/react-query";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { loseNetworkIn } from "@/test/network-gone";
import { server } from "@/test/server";
import { refuse, renderSignedIn } from "../../shared/test-support";
import type { RentalNotice } from "../api/use-rental-notices";
import { RentalNoticesBlock } from "./rental-notices";

const both = ["property:read", "property:write", "customer:document"];
const notice = (rental_id: string, dates: Partial<RentalNotice["notice"]>): RentalNotice => ({
  property_id: "a",
  code: "IM-0001",
  title: "Casa Exemplo",
  rental_id,
  rental_version: 4,
  notice: { kind: "end", date: "2026-12-15", until: null, is_past: true, ...dates },
});
const renewal = notice("d", { kind: "renewal", date: "2026-12-15", until: "2027-06-15", is_past: false });

let notices: RentalNotice[];
let reads: number;
let dismissed: string[];

beforeEach(() => {
  reads = 0;
  dismissed = [];
  server.use(
    http.get("*/api/properties/rental-notices", () => {
      reads++;
      return HttpResponse.json({ data: notices, meta: { page: 1, per_page: 5, total: notices.length } });
    }),
    http.post("*/api/properties/a/rentals/:id/renewal-dismissal", ({ params, request }) => {
      dismissed.push(`${String(params.id)}${new URL(request.url).search}`);
      notices = notices.filter(({ rental_id }) => rental_id !== params.id);
      return new HttpResponse(null, { status: 204 });
    }),
  );
});

describe("rentals to follow, on Início", () => {
  it("says each notice, before and after its date", async () => {
    notices = [
      notice("a", {}),
      notice("a", { kind: "adjustment" }),
      notice("a", { kind: "guarantee_end" }),
      notice("b", { is_past: false }),
      notice("b", { kind: "adjustment", is_past: false }),
      notice("b", { kind: "guarantee_end", is_past: false }),
      renewal,
    ];
    renderSignedIn(<RentalNoticesBlock />, both);
    const rows = await screen.findAllByRole("listitem");
    expect(rows.map((row) => row.querySelector("p")?.textContent?.replace("IM-0001 · ", ""))).toEqual([
      "Prazo terminou em 15/12/2026. Diga o que aconteceu.",
      "Reajuste era em 15/12/2026",
      "Garantia terminou em 15/12/2026",
      "Prazo termina em 15/12/2026",
      "Reajuste em 15/12/2026",
      "Garantia termina em 15/12/2026",
      "O inquilino pode pedir a renovação na Justiça até 15/06/2027, se o contrato cumprir as condições da lei.",
    ]);
    expect(within(rows[0]!).getByRole("link")).toHaveAttribute("href", "/imoveis/a");
  });

  it("takes the renewal away with 'Entendi', and goes to the next row", async () => {
    notices = [renewal, notice("b", {})];
    renderSignedIn(<RentalNoticesBlock />, both);
    await userEvent.click(await screen.findByRole("button", { name: "Entendi: renovação do imóvel IM-0001" }));
    await waitFor(() => expect(screen.getAllByRole("listitem")).toHaveLength(1));
    expect(dismissed).toEqual(["d?version=4"]);
    await waitFor(() => expect(screen.getByRole("listitem")).toHaveFocus());
  });

  it("says that it may have been done without waiting for the network to come back", async () => {
    notices = [renewal];
    server.use(http.post("*/api/properties/a/rentals/:id/renewal-dismissal", () => HttpResponse.error()));
    const { client } = renderSignedIn(<><RentalNoticesBlock /><Toaster /></>, both);
    const button = await screen.findByRole("button", { name: /^Entendi/ });
    loseNetworkIn(client, "*/api/properties/rental-notices");
    await userEvent.click(button);
    expect(await screen.findByText("Não deu para confirmar se o aviso foi dispensado. Verifique sua conexão e confira no Início antes de repetir.")).toBeInTheDocument();
    expect(onlineManager.isOnline()).toBe(false);
    expect(button).toHaveAttribute("aria-disabled", "false");
  });

  // The first may reach the server after its answer was given up, and be what refuses the second.
  it("still says that it may have been done when the next try is refused", async () => {
    notices = [renewal];
    let answers = 0;
    server.use(
      http.post("*/api/properties/a/rentals/:id/renewal-dismissal", () => {
        answers += 1;
        return answers === 1 ? HttpResponse.error() : refuse(409, "Conflito", null, "conflict");
      }),
    );
    renderSignedIn(<><RentalNoticesBlock /><Toaster /></>, both);
    const button = await screen.findByRole("button", { name: /^Entendi/ });
    for (const times of [1, 2]) {
      await userEvent.click(button);
      await waitFor(() => expect(answers).toBe(times));
      await waitFor(() => expect(button).toHaveAttribute("aria-disabled", "false"));
    }
    expect(await screen.findByText(/^Não deu para confirmar se o aviso foi dispensado\./)).toBeInTheDocument();
    expect(screen.queryByText(/não foi salva/)).not.toBeInTheDocument();
  });

  it("goes to the title of the page when the only notice leaves with its block", async () => {
    notices = [renewal];
    renderSignedIn(
      <>
        <h1 tabIndex={-1}>Início</h1>
        <RentalNoticesBlock />
      </>,
      both,
    );
    await userEvent.click(await screen.findByRole("button", { name: /^Entendi/ }));
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
    expect(screen.queryByRole("heading", { name: /Locações para acompanhar/ })).not.toBeInTheDocument();
  });

  it("asks the captor in an agency too, where nobody registers a property yet", async () => {
    notices = [notice("a", {}), renewal];
    renderSignedIn(<RentalNoticesBlock />, both, true, false, "agency", false);
    expect(await screen.findByText("· Prazo terminou em 15/12/2026. Diga o que aconteceu.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Entendi/ })).toBeInTheDocument();
  });

  it("asks nothing from who cannot change", async () => {
    notices = [notice("a", {}), renewal];
    renderSignedIn(<RentalNoticesBlock />, ["property:read", "property:write"]);
    expect(await screen.findByText("· Prazo terminou em 15/12/2026.")).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it.each([
    ["while properties are off", both, false],
    ["without the permission to read them", ["customer:document"], true],
  ])("reads nothing %s", async (_, permissions, enabled) => {
    notices = [renewal];
    const { client, container } = renderSignedIn(<RentalNoticesBlock />, permissions, enabled);
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(reads).toBe(0);
    expect(container).toBeEmptyDOMElement();
  });
});
