import { useEffect, useEffectEvent, useRef, useState } from "react";
import { failureText } from "@/components/shared/failure-text";
import { ApiError } from "@/lib/api/client";
import { capitalized, type PhotoAlbum } from "./photo-album";
import { usePhotoWrites, type PhotoKeys } from "./use-photos";

export type Upload = PhotoKeys & {
  file: File;
  progress: number;
  state: "waiting" | "sending" | "failed";
  problem?: string;
  // Sending the same file again would give the same answer.
  isFinal?: boolean;
};

const maxBytes = 20 * 1024 * 1024;
export const photoTypes = ["image/jpeg", "image/png", "image/webp"];

function fileProblem({ name, size, type }: File, { many, one }: PhotoAlbum) {
  if (/hei[cf]/.test(type) || /\.hei[cf]$/i.test(name)) {
    return `${capitalized(many)} HEIC ainda não são aceitas. Envie em JPG, ou tire um print da ${one} e envie o print.`;
  }
  if (type && !photoTypes.includes(type)) return "Este arquivo não é JPG, PNG ou WebP.";
  if (size > maxBytes) return `A ${one} passa de 20 MB. Envie uma versão menor ou um print dela.`;
}

const leftThePage = "O envio parou porque você saiu da página.";

export function photoFailure(error: unknown) {
  if (error instanceof ApiError && error.detail?.code.startsWith("photo_")) return error.detail.message;
  return failureText(error instanceof Error ? error : new Error());
}

// The next ones would be refused too, after being sent in full.
const stopsTheOthers = (error: unknown) =>
  error instanceof ApiError &&
  ([401, 403, 404, 429].includes(error.status) || !!error.detail?.code.startsWith("photo_"));
const isRefused = (error: unknown) =>
  error instanceof ApiError && (error.status === 422 || error.detail?.code === "refused");

// One at a time, in the order chosen. Trying again repeats the keys, so a lost answer never gives two photos.
export function usePhotoUploads(album: PhotoAlbum) {
  const { reload, send } = usePhotoWrites(album);
  const [uploads, setUploads] = useState<Upload[]>([]);
  const [outcome, setOutcome] = useState<"finished" | "cancelled">();
  const queue = useRef<Upload[]>([]);
  const running = useRef<AbortController>(null);

  const left = useRef(false);
  const readAgain = useEffectEvent(() => void reload());

  // Next keeps the page left behind with its state, and runs the effects again when the person comes back.
  useEffect(() => {
    if (left.current) readAgain();
    left.current = false;
    return () => {
      if (!running.current) return;
      left.current = true;
      queue.current = [];
      running.current.abort();
      setUploads((all) =>
        all.map((upload) => (upload.state === "failed" ? upload : { ...upload, state: "failed", problem: leftThePage })),
      );
    };
  }, []);

  const change = (action_id: string, part: Partial<Upload>) =>
    setUploads((all) => all.map((upload) => (upload.action_id === action_id ? { ...upload, ...part } : upload)));
  const drop = (action_id: string) => setUploads((all) => all.filter((upload) => upload.action_id !== action_id));

  async function run() {
    if (running.current) return;
    for (let upload = queue.current.shift(); upload; upload = queue.current.shift()) {
      const { action_id, batch_id, file, place } = upload;
      const controller = new AbortController();
      running.current = controller;
      change(action_id, { state: "sending", progress: 0, problem: undefined });
      try {
        await send(file, { action_id, batch_id, place }, {
          onProgress: (progress) => change(action_id, { progress }),
          signal: controller.signal,
        });
        await reload();
        drop(action_id);
      } catch (error) {
        if (controller.signal.aborted) continue;
        const failed = { state: "failed" as const, problem: photoFailure(error), isFinal: isRefused(error) };
        change(action_id, failed);
        if (stopsTheOthers(error)) {
          for (const { action_id } of queue.current.splice(0)) change(action_id, failed);
        }
      } finally {
        running.current = null;
      }
      setOutcome((last) => (controller.signal.aborted ? last : queue.current.length === 0 ? "finished" : undefined));
    }
  }

  function enqueue(added: Upload[]) {
    queue.current.push(...added);
    setOutcome(queue.current.length > 0 || running.current ? undefined : "finished");
    void run();
  }

  return {
    uploads,
    outcome,
    add(files: File[]) {
      const batch_id = crypto.randomUUID();
      const added = files.map((file, index): Upload => {
        const problem = fileProblem(file, album);
        const keys = { action_id: crypto.randomUUID(), batch_id, place: index + 1 };
        return { ...keys, file, progress: 0, state: problem ? "failed" : "waiting", problem, isFinal: !!problem };
      });
      setUploads((all) => [...all, ...added]);
      enqueue(added.filter(({ problem }) => !problem));
    },
    retry(again: Upload[]) {
      for (const { action_id } of again) change(action_id, { state: "waiting", problem: undefined });
      enqueue(again);
    },
    dismiss(action_id: string) {
      queue.current = queue.current.filter((upload) => upload.action_id !== action_id);
      drop(action_id);
    },
    cancel() {
      const waiting = queue.current.splice(0).map((upload) => upload.action_id);
      running.current?.abort();
      setUploads((all) => all.filter(({ action_id, state }) => state === "failed" && !waiting.includes(action_id)));
      setOutcome("cancelled");
      void reload();
    },
  };
}
