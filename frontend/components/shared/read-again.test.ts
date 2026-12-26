import { onlineManager, QueryClient, QueryObserver } from "@tanstack/react-query";
import { afterEach, expect, it, vi } from "vitest";
import { readAgain, readAllAgain, whileOnline } from "./read-again";

const queryKey = ["ficha"];

afterEach(() => onlineManager.setOnline(true));

function shown(queryFn: () => Promise<string>) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: 2, retryDelay: 1 } } });
  client.setQueryData(queryKey, "antes");
  const stop = new QueryObserver(client, { queryKey, queryFn, staleTime: Infinity }).subscribe(() => {});
  return { client, stop };
}

it("gives what came, also when it is the same as before", async () => {
  const { client, stop } = shown(async () => "antes");
  await expect(readAgain(client, queryKey)).resolves.toBe("antes");
  stop();
});

it("fails with the reading", async () => {
  const { client, stop } = shown(() => Promise.reject(new Error("caiu")));
  await expect(readAgain(client, queryKey)).rejects.toThrow("caiu");
  stop();
});

it("fails without network, and the reading that waited still comes when it is back", async () => {
  const { client, stop } = shown(async () => "depois");
  onlineManager.setOnline(false);
  await expect(readAgain(client, queryKey)).rejects.toThrow();
  expect(client.getQueryData(queryKey)).toBe("antes");
  onlineManager.setOnline(true);
  client.getQueryCache().onOnline();
  await vi.waitFor(() => expect(client.getQueryData(queryKey)).toBe("depois"));
  stop();
});

it("does not wait for the network that went away between two tries", async () => {
  const { client, stop } = shown(() => {
    onlineManager.setOnline(false);
    return Promise.reject(new Error("caiu"));
  });
  await expect(readAgain(client, queryKey)).rejects.toThrow("Nothing new");
  stop();
});

it("fails when nobody has read it before", async () => {
  await expect(readAgain(new QueryClient(), queryKey)).rejects.toThrow();
});

it("waits for what is read again, and not for the network that went away meanwhile", async () => {
  const { client, stop } = shown(async () => "depois");
  await whileOnline(client.invalidateQueries({ queryKey }));
  expect(client.getQueryData(queryKey)).toBe("depois");
  stop();
  const other = shown(() => {
    onlineManager.setOnline(false);
    return Promise.reject(new Error("caiu"));
  });
  await whileOnline(other.client.invalidateQueries({ queryKey }));
  expect(other.client.getQueryData(queryKey)).toBe("antes");
  other.stop();
});

it("reads every list again, and fails with one of them or without network", async () => {
  let queryFn = async () => "depois";
  const { client, stop } = shown(() => queryFn());
  await readAllAgain(client, []);
  expect(client.getQueryData(queryKey)).toBe("depois");
  queryFn = () => Promise.reject(new Error("caiu"));
  await expect(readAllAgain(client, [])).rejects.toThrow("caiu");
  onlineManager.setOnline(false);
  await expect(readAllAgain(client, [])).rejects.toThrow("Nothing new");
  stop();
});
