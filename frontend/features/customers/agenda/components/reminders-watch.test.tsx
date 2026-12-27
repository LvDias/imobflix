import { act } from "@testing-library/react";
import { toast } from "sonner";
import { beforeEach, expect, it, vi } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { canSound, playReminder } from "./reminder-sound";
import { RemindersWatch } from "./reminders-watch";
import { followUp, serveFollowUps } from "./test-support";

vi.mock("./reminder-sound", () => ({ canSound: vi.fn(), playReminder: vi.fn() }));

const wait = (time: number) => act(() => new Promise((resolve) => setTimeout(resolve, time)));
const notices = () => toast.getToasts().map((notice) => "title" in notice && notice.title);

let rows: components["schemas"]["FollowUpDto"][];
let asked: URLSearchParams[];

beforeEach(() => {
  // Noon in São Paulo. Only the clock and what looks at it: the answers come in real time.
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date", "setInterval", "clearInterval"] });
  vi.mocked(canSound).mockReset().mockResolvedValue(true);
  vi.mocked(playReminder).mockReset().mockResolvedValue(true);
  localStorage.setItem("reminders-with-sound", "on");
  rows = [followUp("ligar", 0, { due_time: "12:30" }), followUp("sem-hora", 0)];
  asked = serveFollowUps(() => rows);
  return () => vi.useRealTimers();
});

async function open() {
  const tab = renderSignedIn(<RemindersWatch />);
  await wait(100);
  return tab;
}

// As after a sleep: the hour jumps, and the page looks at it once.
async function at(time: string) {
  vi.setSystemTime(new Date(`2026-12-22T${time}:00-03:00`));
  await act(() => vi.advanceTimersByTimeAsync(15_000));
  await wait(100);
}

it("tells ten minutes before and at the hour, once each, and nothing of what has no hour", async () => {
  await open();
  await at("12:19");
  expect(notices()).toEqual([]);
  await at("12:20");
  expect(notices()).toEqual(["Daqui a pouco, às 12:30"]);
  await at("12:25");
  expect(playReminder).toHaveBeenCalledTimes(1);
  await at("12:30");
  expect(notices()).toEqual(["Marcado para 12:30"]);
  await at("12:35");
  expect(playReminder).toHaveBeenCalledTimes(2);
  expect(asked.every((query) => query.get("assignee") === "me" && query.get("when") === "today")).toBe(true);
});

it("shows in two tabs and sounds in one", async () => {
  await open();
  await open();
  const shown = vi.spyOn(toast, "info");
  await at("12:20");
  expect(shown).toHaveBeenCalledTimes(2);
  expect(playReminder).toHaveBeenCalledTimes(1);
});

it("does not repeat after the page is loaded again, and goes on with the next one", async () => {
  const tab = await open();
  await at("12:20");
  tab.unmount();
  expect(notices()).toEqual([]);
  vi.setSystemTime(new Date("2026-12-22T12:22:00-03:00"));
  await open();
  await at("12:23");
  expect(notices()).toEqual([]);
  expect(playReminder).toHaveBeenCalledTimes(1);
  await at("12:30");
  expect(notices()).toEqual(["Marcado para 12:30"]);
});

it.each([
  ["12:59", ["Marcado para 12:30"]],
  ["13:00", []],
])("after a sleep until %s shows %o", async (time, expected) => {
  await open();
  await at(time);
  expect(notices()).toEqual(expected);
  expect(playReminder).toHaveBeenCalledTimes(expected.length);
});

it("takes away the one that nobody closed when it is too late", async () => {
  await open();
  await at("12:30");
  expect(notices()).toHaveLength(1);
  await at("13:00");
  expect(notices()).toEqual([]);
});

it.each([
  ["completed", () => []],
  ["moved", () => [followUp("ligar", 0, { due_time: "15:00" })]],
])("tells nothing of one that was %s on another device", async (_, after) => {
  await open();
  await at("12:20");
  expect(notices()).toHaveLength(1);
  rows = after();
  await at("12:30");
  expect(notices()).toEqual([]);
  expect(playReminder).toHaveBeenCalledTimes(1);
});

it("shows it without the sound that the browser refuses", async () => {
  vi.mocked(canSound).mockResolvedValue(false);
  await open();
  await at("12:20");
  expect(notices()).toEqual(["Daqui a pouco, às 12:30"]);
  expect(playReminder).not.toHaveBeenCalled();
});

it("asks nothing while it is off", async () => {
  localStorage.setItem("reminders-with-sound", "off");
  await open();
  await at("12:20");
  expect(asked).toHaveLength(0);
  expect(notices()).toEqual([]);
});
