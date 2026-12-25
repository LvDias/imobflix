import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import type { MyDeparture } from "../api/use-record";
import { RequestTermsBlock, WaitingForAccount } from "./my-arrivals-block";

const nothing: MyDeparture = {
  id: "saida",
  agency_name: "Imobiliária Exemplo",
  left_on: "2026-12-20",
  was_removed: false,
  held_deals: 0,
  commissions_to_answer: 0,
  open_requests: 0,
  without_commission: 0,
  customers_arrived: 0,
  customers_waiting: 0,
  documents_erased_customers: 0,
  documents_until_customers: 0,
  properties_arrived: 0,
  properties_total: 0,
  is_delivery_paused: false,
  is_late: false,
};
let departures: MyDeparture[];
let reads: number;

beforeEach(() => {
  reads = 0;
  server.use(
    http.get("*/api/departures", () => {
      reads += 1;
      return HttpResponse.json({ data: departures, meta: { page: 1, per_page: 20, total: departures.length } });
    }),
  );
});

function open(ui: React.ReactNode, isOn = true) {
  const view = renderSignedIn(ui, []);
  view.client.setQueryData(currentUserKey, (user: object) => ({ ...user, departures_enabled: isOn }));
  return view;
}

describe("a request that erases what nobody answers", () => {
  it("is in Início with its day, and leads to the departure", async () => {
    departures = [{ ...nothing, open_requests: 2, requests_until: "2027-01-02" }];
    open(<RequestTermsBlock />);
    const block = within(await screen.findByRole("region", { name: "Pedido de um cliente de Imobiliária Exemplo" }));
    expect(block.getByText(/^Um cliente pediu para apagar dados\./)).toHaveTextContent(
      "Responda até o fim do dia 02/01/2027. Sem resposta, os dados são apagados quando nada mais obrigar a guardá-los.",
    );
    expect(block.getByRole("link", { name: "Ver pedido" })).toHaveAttribute("href", "/configuracoes/seguranca/saidas/saida");
  });

  it("is not there for a request without a term", async () => {
    departures = [{ ...nothing, open_requests: 1, requests_until: null }];
    const { container } = open(<RequestTermsBlock />);
    await waitFor(() => expect(reads).toBe(1));
    expect(container).toBeEmptyDOMElement();
  });
});

describe("the page that creates an account", () => {
  it("says what waits in every departure, and leads to the only one or to the list", async () => {
    departures = [{ ...nothing, customers_waiting: 3, properties_total: 2 }];
    const one = open(<WaitingForAccount />);
    expect(await screen.findByText("3 clientes e 2 imóveis esperam por você.")).toBeInTheDocument();
    expect(screen.getByText(/Crie a conta individual para receber\.$/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver sua saída" })).toHaveAttribute("href", "/configuracoes/seguranca/saidas/saida");
    one.unmount();
    departures = [departures[0]!, { ...nothing, id: "outra", customers_waiting: 1 }, { ...nothing, id: "chegou", customers_arrived: 9 }];
    open(<WaitingForAccount />);
    expect(await screen.findByText("4 clientes e 2 imóveis esperam por você.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver suas saídas" })).toHaveAttribute("href", "/configuracoes/seguranca/saidas");
  });

  it("does not say that the account brings them while the delivery is paused", async () => {
    departures = [{ ...nothing, customers_waiting: 3, is_delivery_paused: true }];
    open(<WaitingForAccount />);
    expect(await screen.findByText(/Crie a conta individual\.$/)).toBeInTheDocument();
  });

  it("says nothing to who has nothing waiting, and does not ask while departures are off", async () => {
    departures = [{ ...nothing, customers_arrived: 3, properties_arrived: 1, properties_total: 1 }];
    const { container, unmount } = open(<WaitingForAccount />);
    await waitFor(() => expect(reads).toBe(1));
    expect(container).toBeEmptyDOMElement();
    unmount();
    open(<WaitingForAccount />, false);
    expect(reads).toBe(1);
  });
});
