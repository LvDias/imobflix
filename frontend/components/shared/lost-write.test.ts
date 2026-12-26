import { afterEach, expect, it, vi } from "vitest";
import { ApiError } from "@/lib/api/client";
import { removedOrGone } from "./lost-write";

const failure = (status: number) => new ApiError(new Response(null, { status }), undefined);
const lost = () => Promise.reject(new TypeError("Failed to fetch"));

afterEach(() => vi.useRealTimers());

it("takes a removal without an answer as done when the item is not in what is read now", async () => {
  await expect(removedOrGone(lost(), "a", async () => [{ id: "b" }])).resolves.toBeUndefined();
  await expect(removedOrGone(Promise.reject(failure(502)), "a", async () => [])).resolves.toBeUndefined();
});

it.each([
  ["the item is still there", async () => [{ id: "a" }]],
  ["the reading is refused", () => Promise.reject(failure(403))],
  ["the reading fails", lost],
])("stays in doubt when %s", async (_, read) => {
  await expect(removedOrGone(lost(), "a", read)).rejects.toThrow("Failed to fetch");
});

it("stays in doubt when the reading takes long", async () => {
  vi.spyOn(AbortSignal, "timeout").mockReturnValueOnce(AbortSignal.abort());
  const slow = removedOrGone(lost(), "a", (signal) =>
    signal.aborted ? Promise.reject(signal.reason) : Promise.resolve([]),
  );
  await expect(slow).rejects.toThrow("Failed to fetch");
});

it("reads nothing after an answer", async () => {
  const read = vi.fn(async () => []);
  await removedOrGone(Promise.resolve(), "a", read);
  await expect(removedOrGone(Promise.reject(failure(409)), "a", read)).rejects.toBeInstanceOf(ApiError);
  expect(read).not.toHaveBeenCalled();
});
