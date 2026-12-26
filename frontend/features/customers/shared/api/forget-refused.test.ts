import { QueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { expect, it } from "vitest";
import { leavesWithAccess, sayDoubt } from "@/components/shared/lasting-notice";
import { ApiError } from "@/lib/api/client";
import { forgetRefused } from "./forget-refused";

const refusal = (status: number, code: string) =>
  new ApiError(new Response(null, { status }), { error: { code, message: "Não encontrado." } });
const gone = refusal(404, "not_found");
const forbidden = refusal(403, "forbidden");

const doubts = () => toast.getToasts().map(({ id }) => id);

function openDeal() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const stop = forgetRefused(client);
  client.setQueryData(["customers", "deal", "d1"], { id: "d1" });
  leavesWithAccess(sayDoubt("item", "Não deu para confirmar se a mudança em “Certidão” foi feita."));
  sayDoubt("plain", "Não deu para confirmar se foi salvo.");
  const refuse = (queryKey: string[], error: Error) =>
    client.fetchQuery({ queryKey, queryFn: () => Promise.reject(error) }).catch(() => {});
  return { client, refuse, stop };
}

it.each([
  ["the deal is not found", ["customers", "deal", "d1"], gone],
  ["the deal is forbidden", ["customers", "deal", "d1"], forbidden],
  ["its checklist is not found", ["customers", "checklist", "d1"], gone],
])("takes the notices with data away with the record when %s", async (_, queryKey, error) => {
  const { client, refuse, stop } = openDeal();
  await refuse(queryKey, error);
  expect(client.getQueryData(["customers", "deal", "d1"])).toBeUndefined();
  expect(doubts()).toEqual(["doubt-plain"]);
  stop();
});

it.each([
  ["a deal that was not open", ["customers", "deal", "d2"], gone],
  ["a reading without a record", ["customers", "board"], forbidden],
  ["a failure that is no refusal", ["customers", "deal", "d1"], refusal(500, "internal")],
])("keeps every notice after %s", async (_, queryKey, error) => {
  const { refuse, stop } = openDeal();
  await refuse(queryKey, error);
  expect(doubts()).toEqual(expect.arrayContaining(["doubt-plain", "doubt-item"]));
  stop();
});
