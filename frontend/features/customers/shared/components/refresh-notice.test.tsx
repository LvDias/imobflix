import { focusManager, QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { RefreshNotice } from "./refresh-notice";

afterEach(() => focusManager.setFocused(undefined));

it("does not blame the network when the next attempt waits for the page to have the focus", async () => {
  const client = new QueryClient();
  client.setQueryData(["record"], "Bia Teste");
  let isFailing = true;
  function Record() {
    const query = useQuery({
      queryKey: ["record"],
      queryFn: () => (isFailing ? Promise.reject(new Error("500")) : "Leo Teste"),
      retry: 2,
      retryDelay: 0,
    });
    return (
      <>
        <p>{query.data}</p>
        <RefreshNotice query={query} onRetry={() => void query.refetch()} />
      </>
    );
  }
  focusManager.setFocused(false);
  render(
    <QueryClientProvider client={client}>
      <Record />
    </QueryClientProvider>,
  );
  expect(await screen.findByText("Não foi possível atualizar.")).toBeInTheDocument();
  expect(screen.queryByText(/Sem conexão/)).not.toBeInTheDocument();
  isFailing = false;
  await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
  expect(await screen.findByText("Leo Teste")).toBeInTheDocument();
  expect(screen.queryByText("Não foi possível atualizar.")).not.toBeInTheDocument();
});
