import { useSyncExternalStore } from "react";

const choiceKey = "reminders-with-sound";
const toldKey = "reminders-told";
const changed = "reminders-changed";
const day = 24 * 60 * 60_000;

type Choice = "on" | "off";
type Told = Record<string, { at: number; sounded: boolean }>;

function readChoice(): Choice | null {
  try {
    const choice = localStorage.getItem(choiceKey);
    return choice === "on" || choice === "off" ? choice : null;
  } catch {
    return null;
  }
}

// Returns whether the browser kept it.
export function choose(choice: Choice) {
  try {
    localStorage.setItem(choiceKey, choice);
  } catch {
    return false;
  }
  window.dispatchEvent(new Event(changed));
  return true;
}

function watchChoice(onChange: () => void) {
  window.addEventListener("storage", onChange);
  window.addEventListener(changed, onChange);
  return () => {
    window.removeEventListener("storage", onChange);
    window.removeEventListener(changed, onChange);
  };
}

export const useReminderChoice = () => useSyncExternalStore(watchChoice, readChoice, () => null);

function readTold(): Told {
  try {
    return JSON.parse(localStorage.getItem(toldKey) ?? "{}") ?? {};
  } catch {
    return {};
  }
}

// What this tab does with a reminder. A page that was not open when it came (`wasOpen`) only tells what no other told, and
// one tab makes the sound. In a lock, so that two tabs never read the same list.
export function claimReminder(reminder: string, { wasOpen, sounds }: { wasOpen: boolean; sounds: boolean }) {
  return navigator.locks.request("reminders", () => {
    const now = Date.now();
    const told = Object.fromEntries(Object.entries(readTold()).filter(([, { at }]) => now - at < day));
    const before = told[reminder];
    const shows = !before || wasOpen;
    const isLoud = shows && sounds && !before?.sounded;
    told[reminder] = { at: now, sounded: isLoud || Boolean(before?.sounded) };
    try {
      localStorage.setItem(toldKey, JSON.stringify(told));
    } catch {}
    return { shows, isLoud };
  });
}
