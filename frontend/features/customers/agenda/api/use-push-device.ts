import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";

const pushKey = ["push-device"];

export const acceptsPush = () => "serviceWorker" in navigator && "PushManager" in window && "Notification" in window;

async function subscription() {
  const worker = await navigator.serviceWorker.getRegistration();
  return worker?.pushManager.getSubscription();
}

// Null: turned off in the server.
export function usePushDevice() {
  return useQuery({
    queryKey: pushKey,
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/me/push-device");
      if (response.status === 404) return null;
      if (!data) throw new ApiError(response, error);
      const { public_key: publicKey, is_on: isKnown } = data.data;
      const isOn = isKnown && acceptsPush() && Notification.permission === "granted" && Boolean(await subscription());
      return { publicKey, isOn };
    },
  });
}

async function turnOn(publicKey: string) {
  await navigator.serviceWorker.register("/sw.js");
  const { pushManager } = await navigator.serviceWorker.ready;
  // One of another person, or made with a key that the server no longer has.
  await (await pushManager.getSubscription())?.unsubscribe();
  const made = await pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: publicKey });
  const { endpoint, keys } = made.toJSON();
  const { error, response } = await api.PUT("/api/me/push-device", {
    body: { endpoint, p256dh: keys?.p256dh, auth: keys?.auth },
  });
  if (!response.ok) throw new ApiError(response, error);
}

async function turnOff() {
  const { error, response } = await api.DELETE("/api/me/push-device");
  if (!response.ok) throw new ApiError(response, error);
  await (await subscription())?.unsubscribe();
}

// With the public key it turns on; with null, off.
export function useChoosePush() {
  const queryClient = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: (publicKey: string | null) => (publicKey ? turnOn(publicKey) : turnOff()),
    onSettled: () => queryClient.invalidateQueries({ queryKey: pushKey }),
  });
}
