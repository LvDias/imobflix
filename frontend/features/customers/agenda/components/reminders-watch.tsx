"use client";

import Link from "next/link";
import { useEffect, useEffectEvent, useRef } from "react";
import { toast } from "sonner";
import { lastingNotice, leavesWithAccess, twoButtons } from "@/components/shared/lasting-notice";
import type { FollowUp } from "@/features/customers/shared/components/follow-ups";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { useFollowUpsToRemind } from "../api/use-reminders";
import { claimReminder, useReminderChoice } from "./reminder-choice";
import { reminderOf } from "./reminder-of";
import { canSound, playReminder } from "./reminder-sound";

// By the clock and not by one long wait, which stops while the computer sleeps.
const lookEvery = 15_000;
const justRead = 30_000;

export function RemindersWatch() {
  const { data: user } = useCurrentUser();
  const isOn = useReminderChoice() === "on";
  return isOn && user?.workspace?.permissions.includes("customer:read") ? <Watch /> : null;
}

const noticeOf = (id: string) => `reminder-${id}`;

function show({ id, action, contact }: FollowUp, title: string) {
  const notice = toast.info(title, {
    ...lastingNotice,
    id: noticeOf(id),
    description: `${action} · ${contact.name}`,
    action: (
      <Link data-button href="/agenda?ver=follow-ups" className="ml-0!" onClick={() => toast.dismiss(noticeOf(id))}>
        Ver na agenda
      </Link>
    ),
    cancel: lastingNotice.action,
    classNames: twoButtons,
  });
  leavesWithAccess(notice);
}

function Watch() {
  const { data, dataUpdatedAt, refetch } = useFollowUpsToRemind();
  // The follow-ups already told here, each with its last reminder.
  const told = useRef(new Map<string, string>());
  const openSince = useRef(Infinity);
  const isLooking = useRef(false);
  const isGone = useRef(false);

  const dueNow = (rows: FollowUp[]) =>
    rows.flatMap((followUp) => {
      const reminder = reminderOf(followUp, Date.now());
      return reminder ? [{ followUp, reminder }] : [];
    });
  const isNew = ({ followUp, reminder }: ReturnType<typeof dueNow>[number]) =>
    told.current.get(followUp.id) !== reminder.key;

  const tellNew = async () => {
    let due = dueNow(data ?? []);
    if (due.some(isNew) && Date.now() - dataUpdatedAt > justRead) {
      const read = await refetch();
      // Too many requests is as no network: what was read before is told, and nothing asks again at each look.
      if (read.error instanceof ApiError && read.error.status < 500 && read.error.status !== 429) return;
      due = dueNow(read.data ?? []);
    }
    for (const id of told.current.keys()) {
      if (due.some(({ followUp }) => followUp.id === id)) continue;
      toast.dismiss(noticeOf(id));
      told.current.delete(id);
    }
    const news = due.filter(isNew);
    if (news.length === 0) return;
    const sounds = await canSound();
    let isLoud = false;
    for (const { followUp, reminder } of news) {
      const claim = await claimReminder(reminder.key, { wasOpen: openSince.current <= reminder.since, sounds });
      if (isGone.current) return;
      told.current.set(followUp.id, reminder.key);
      if (claim.shows) show(followUp, reminder.title);
      isLoud ||= claim.isLoud;
    }
    if (isLoud) await playReminder();
  };
  const look = useEffectEvent(async () => {
    if (isLooking.current) return;
    isLooking.current = true;
    try {
      await tellNew();
    } finally {
      isLooking.current = false;
    }
  });

  useEffect(() => {
    const shown = told.current;
    isGone.current = false;
    openSince.current = Date.now();
    const timer = setInterval(() => void look(), lookEvery);
    const onReturn = () => void look();
    // A page that was loaded again only gets to sound after a touch.
    const onTouch = () => void canSound();
    document.addEventListener("visibilitychange", onReturn);
    window.addEventListener("click", onTouch, true);
    window.addEventListener("keydown", onTouch, true);
    return () => {
      isGone.current = true;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", onReturn);
      window.removeEventListener("click", onTouch, true);
      window.removeEventListener("keydown", onTouch, true);
      for (const id of shown.keys()) toast.dismiss(noticeOf(id));
      shown.clear();
    };
  }, []);
  useEffect(() => void look(), [data]);

  return null;
}
