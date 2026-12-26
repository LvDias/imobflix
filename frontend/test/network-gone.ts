import { onlineManager, type QueryClient } from "@tanstack/react-query";
import { act } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { onTestFinished } from "vitest";
import { server } from "./server";

// The network goes away while `path` is read again: the reading fails once and waits for the network before the next try.
export function loseNetworkIn(client: QueryClient, path: string) {
  const tries = { retry: 2, retryDelay: 1 };
  client.setDefaultOptions({ ...client.getDefaultOptions(), queries: tries });
  for (const query of client.getQueryCache().getAll()) query.setOptions({ ...query.options, ...tries });
  const back = () => act(() => onlineManager.setOnline(true));
  onTestFinished(back);
  server.use(
    http.get(
      path,
      () => {
        onlineManager.setOnline(false);
        return HttpResponse.error();
      },
      { once: true },
    ),
  );
  return back;
}
