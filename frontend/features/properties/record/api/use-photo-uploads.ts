import { useEffect, useRef, useState } from "react";
import { failureText } from "@/components/shared/failure-text";
import { ApiError } from "@/lib/api/client";
import { usePhotoWrites, type PhotoKeys } from "./use-photos";

export type Upload = PhotoKeys & {
  file: File;
  progress: number;
  state: "waiting" | "sending" | "failed";
  problem?: string;
  // Sending the same file again would give the same answer.
  isFinal?: boolean;
};

export const maxPhotos = 40;
const maxBytes = 20 * 1024 * 1024;
export const photoTypes = ["image/jpeg", "image/png", "image/webp"];

function fileProblem({ name, size, type }: File) {
  if (/hei[cf]/.test(type) || /\.hei[cf]$/i.test(name)) return "Fotos HEIC ainda não são aceitas. Envie em JPG, PNG ou WebP.";
  if (type && !photoTypes.includes(type)) return "Este arquivo não é JPG, PNG ou WebP.";
  if (size > maxBytes) return "A foto passa de 20 MB.";
}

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
export function usePhotoUploads(propertyId: string) {
  const { reload, send } = usePhotoWrites(propertyId);
  const [uploads, setUploads] = useState<Upload[]>([]);
  const queue = useRef<Upload[]>([]);
  const running = useRef<AbortController>(null);

  useEffect(
    () => () => {
      queue.current = [];
      running.current?.abort();
    },
    [],
  );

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
    }
  }

  function enqueue(added: Upload[]) {
    queue.current.push(...added);
    void run();
  }

  return {
    uploads,
    add(files: File[]) {
      const batch_id = crypto.randomUUID();
      const added = files.map((file, index): Upload => {
        const problem = fileProblem(file);
        const keys = { action_id: crypto.randomUUID(), batch_id, place: index + 1 };
        return { ...keys, file, progress: 0, state: problem ? "failed" : "waiting", problem, isFinal: !!problem };
      });
      setUploads((all) => [...all, ...added]);
      enqueue(added.filter(({ problem }) => !problem));
    },
    retry(upload: Upload) {
      change(upload.action_id, { state: "waiting", problem: undefined });
      enqueue([upload]);
    },
    dismiss(action_id: string) {
      queue.current = queue.current.filter((upload) => upload.action_id !== action_id);
      drop(action_id);
    },
    cancel() {
      const left = queue.current.splice(0).map((upload) => upload.action_id);
      running.current?.abort();
      setUploads((all) => all.filter(({ action_id, state }) => state === "failed" && !left.includes(action_id)));
      void reload();
    },
  };
}
