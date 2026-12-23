import { useCallback, useEffect, useRef, useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { sendStatement, type Upload } from "./imports";

export function useUpload(bookId: string) {
  const sending = useRef<AbortController>(null);
  const [progress, setProgress] = useState(0);
  const { mutateAsync, isPending, error, reset } = useMutation({
    networkMode: "always",
    mutationFn: ({ upload, signal }: { upload: Upload; signal: AbortSignal }) =>
      sendStatement(bookId, upload, { onProgress: (fraction) => !signal.aborted && setProgress(fraction), signal }),
  });

  const cancel = useCallback(() => {
    sending.current?.abort();
    sending.current = null;
    reset();
  }, [reset]);
  useEffect(() => cancel, [cancel]);

  const send = async (upload: Upload) => {
    if (sending.current) return;
    const controller = new AbortController();
    sending.current = controller;
    setProgress(0);
    try {
      const answer = await mutateAsync({ upload, signal: controller.signal });
      return controller.signal.aborted ? undefined : answer;
    } catch (failure) {
      if (!controller.signal.aborted) throw failure;
    } finally {
      if (sending.current === controller) sending.current = null;
    }
  };
  return { send, cancel, progress, pending: isPending, error, reset };
}
