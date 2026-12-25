import { focusManager, onlineManager, QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { OfflineNotice } from "./offline-notice";

afterEach(() => {
  focusManager.setFocused(undefined);
  act(() => onlineManager.setOnline(true));
});

const text = "Sem conexão. Os dados são atualizados quando a internet voltar.";

function Page({ enabled = true }: { enabled?: boolean }) {
  const { data = "Carregando…" } = useQuery({ queryKey: ["page"], queryFn: () => "Livro Exemplo", enabled });
  return <p>{data}</p>;
}

function open(page: React.ReactNode, client = new QueryClient()) {
  render(
    <QueryClientProvider client={client}>
      <OfflineNotice />
      <PageLeftBehind>{page}</PageLeftBehind>
    </QueryClientProvider>,
  );
}

it("says why a first reading does not come, until the network is back", async () => {
  onlineManager.setOnline(false);
  open(<Page />);
  expect(await screen.findByRole("alert")).toHaveTextContent(text);
  expect(screen.getByText("Carregando…")).toBeInTheDocument();
  act(() => onlineManager.setOnline(true));
  expect(await screen.findByText("Livro Exemplo")).toBeInTheDocument();
  expect(screen.queryByText(text)).not.toBeInTheDocument();
});

it("says it also over what was read before", async () => {
  const client = new QueryClient();
  client.setQueryData(["page"], "Livro Antigo", { updatedAt: 1 });
  onlineManager.setOnline(false);
  open(<Page />, client);
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(screen.getByText("Livro Antigo")).toBeInTheDocument();
});

it("says nothing of what the page does not read", async () => {
  onlineManager.setOnline(false);
  open(<Page enabled={false} />);
  await act(() => new Promise((resolve) => setTimeout(resolve, 20)));
  expect(screen.queryByText(text)).not.toBeInTheDocument();
});

it("goes away with the page that was waiting", async () => {
  onlineManager.setOnline(false);
  open(<Page />);
  await screen.findByText(text);
  await hidePage(true);
  expect(screen.queryByText(text)).not.toBeInTheDocument();
});

it("does not blame the network for a reading that waits for the page to have the focus", async () => {
  const client = new QueryClient({ defaultOptions: { queries: { retryDelay: 0 } } });
  function Failing() {
    const { isPaused } = useQuery({ queryKey: ["page"], queryFn: () => Promise.reject(new Error("500")) });
    return isPaused && <p>Parada</p>;
  }
  focusManager.setFocused(false);
  open(<Failing />, client);
  expect(await screen.findByText("Parada")).toBeInTheDocument();
  expect(screen.queryByText(text)).not.toBeInTheDocument();
});
