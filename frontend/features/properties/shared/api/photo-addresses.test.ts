import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { addressesWait, coversWait, keepCovers } from "./photo-addresses";

const minute = 60_000;
const list = (signature: number, id = "a") => ({
  data: [
    {
      id: "casa",
      cover: {
        id,
        status: "ready" as const,
        is_cover: true,
        created_at: "2026-12-25T12:00:00Z",
        versions: [{ width: 320, height: 240, url: `https://files.example.com/${id}?signature=${signature}` }],
      },
    },
    { id: "terreno", cover: null },
  ],
  meta: { total: 2 },
});
const urlOf = ({ data }: { data: { cover?: { versions: { url: string }[] } | null }[] }) => data[0].cover?.versions[0].url;

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

it("keeps the address of a cover until it is about to end, and never the one of another cover", () => {
  const first = keepCovers(list(1), undefined);
  vi.advanceTimersByTime(5 * minute);
  const again = keepCovers(list(2), first);
  expect(urlOf(again)).toBe("https://files.example.com/a?signature=1");
  expect(addressesWait(again.addresses)).toBe(3 * minute);
  expect(urlOf(keepCovers(list(3, "b"), again))).toBe("https://files.example.com/b?signature=3");

  vi.advanceTimersByTime(3 * minute);
  const renewed = keepCovers(list(4), again);
  expect(urlOf(renewed)).toBe("https://files.example.com/a?signature=4");
  expect(coversWait(renewed)).toBe(8 * minute);
});

it("takes the new files of a photo that was made again", () => {
  const made = list(2);
  made.data[0].cover!.versions[0].url = "https://files.example.com/a-with-logo?signature=2";
  expect(urlOf(keepCovers(made, keepCovers(list(1), undefined)))).toBe("https://files.example.com/a-with-logo?signature=2");
});

it("does not read again a list without covers", () => {
  expect(coversWait(keepCovers({ data: [{ cover: null }] }, undefined))).toBe(false);
});
