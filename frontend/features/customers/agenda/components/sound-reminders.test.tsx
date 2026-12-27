import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { SoundReminders, SoundRemindersButton } from "./sound-reminders";

const press = (name: string) => userEvent.click(screen.getByRole("button", { name }));
const choice = () => localStorage.getItem("reminders-with-sound");

const played = vi.fn();
const volume = { gain: { setValueAtTime: vi.fn(), exponentialRampToValueAtTime: vi.fn() }, connect: vi.fn() };
let accepts = true;

// The module keeps one for the whole file. When the browser refuses, `resume` stays without an answer.
class Audio {
  currentTime = 0;
  createOscillator = () => ({ frequency: {}, connect: () => volume, start: played, stop: vi.fn() });
  createGain = () => volume;
  resume = () => new Promise<void>((resolve) => accepts && resolve());
  get state() {
    return accepts ? "running" : "suspended";
  }
}

beforeEach(() => {
  played.mockReset();
  vi.stubGlobal("AudioContext", Audio);
});
afterEach(() => vi.unstubAllGlobals());

it("turns on with the sound, keeps the focus, and turns off", async () => {
  accepts = true;
  render(<SoundReminders />);
  await press("Ativar avisos com som");
  expect(choice()).toBe("on");
  await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("O som tocou agora."));
  expect(played).toHaveBeenCalledTimes(2);
  expect(screen.getByRole("button", { name: "Testar o som" })).toHaveFocus();
  await press("Desligar avisos");
  expect(choice()).toBe("off");
  expect(screen.getByRole("button", { name: "Ativar avisos com som" })).toHaveFocus();
});

it("says that the browser refused the sound, with the notices on", async () => {
  accepts = false;
  render(<SoundReminders />);
  await press("Ativar avisos com som");
  await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("O navegador não deixou tocar o som."));
  expect(played).not.toHaveBeenCalled();
  expect(choice()).toBe("on");
});

it("in the agenda, is one button that says how it is and opens the rest", async () => {
  accepts = true;
  localStorage.clear();
  render(<SoundRemindersButton />);
  expect(screen.queryByRole("heading")).not.toBeInTheDocument();
  await press("Avisos com som: desligados");
  expect(screen.getByRole("dialog", { name: "Avisos com som" })).toBeInTheDocument();
  await press("Ativar avisos com som");
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Avisos com som: ligados" })).toHaveFocus();
});
