import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";

const pushKey = ["push-device"];

export const acceptsPush = () => "serviceWorker" in navigator && "PushManager" in window && "Notification" in window;

async function subscription() {
  const worker = await navigator.serviceWorker.getRegistration();
  return worker?.pushManager.getSubscription();
}

const isAllowed = () => acceptsPush() && Notification.permission === "granted";

// Of the server the subscription was made for, as the API writes it.
async function keyInUse() {
  const key = (await subscription())?.options.applicationServerKey;
  if (!key) return null;
  return btoa(String.fromCharCode(...new Uint8Array(key))).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
}

// One tab at a time: the subscription is of the browser, and another tab would undo it before the server knew.
const alone = <T>(change: () => Promise<T>) => navigator.locks.request("push-device", change);

// Who turned it on here goes on having it when the key of the server changes, or the browser drops the subscription.
function keepOn(publicKey: string) {
  return alone(async () => {
    if ((await keyInUse()) !== publicKey) await turnOn(publicKey);
  });
}

// Null: turned off in the server.
export function usePushDevice({ enabled = true } = {}) {
  return useQuery({
    queryKey: pushKey,
    enabled,
    // It is read in every page of who allowed the notices, and almost never changes.
    staleTime: 60 * 60_000,
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/me/push-device");
      if (response.status === 404) return null;
      if (!data) throw new ApiError(response, error);
      const { public_key: publicKey, is_on: isKnown } = data.data;
      if (!isKnown || !isAllowed()) return { publicKey, isOn: false };
      const isOn = await keepOn(publicKey).then(
        () => true,
        () => false,
      );
      return { publicKey, isOn };
    },
  });
}

// In every page: only asks the server where the person already allowed it.
export function usePushKeptOn(canBeReminded: boolean) {
  usePushDevice({ enabled: canBeReminded && isAllowed() });
}

async function turnOn(publicKey: string) {
  await navigator.serviceWorker.register("/sw.js");
  const { pushManager } = await navigator.serviceWorker.ready;
  // One of another person, or made for a key that the server no longer has.
  await (await pushManager.getSubscription())?.unsubscribe();
  const made = await pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: publicKey });
  const { endpoint, keys } = made.toJSON();
  try {
    const { error, response } = await api.PUT("/api/me/push-device", {
      body: { endpoint, p256dh: keys?.p256dh, auth: keys?.auth },
    });
    if (!response.ok) throw new ApiError(response, error);
  } catch (error) {
    // The server may not know it: without it here, the next opening tries again.
    await made.unsubscribe();
    throw error;
  }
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
    mutationFn: (publicKey: string | null) => alone(() => (publicKey ? turnOn(publicKey) : turnOff())),
    onSettled: () => queryClient.invalidateQueries({ queryKey: pushKey }),
  });
}
