import { useEffect } from "react";

type Unlisten = () => void | Promise<void>;
export type IpcSubscription = () => Promise<Unlisten>;

/** `listen` can answer before the page has the listener, and removing it that
 * early fails and leaves it there. */
async function remove(unlisten: Unlisten) {
  try {
    await unlisten();
  } catch {
    setTimeout(() => void unlisten(), 1_000);
  }
}

/** Keeps the subscriptions for as long as the component is mounted. They are
 * made in order, and `onReady` runs after the last one. When one cannot be made,
 * all of them are removed; they stay when only `onReady` fails. The first
 * render's callbacks are the ones that are used. */
export function useIpcListeners(
  subscriptions: () => IpcSubscription[],
  onFailure: (reason: unknown) => void = () => {},
  onReady?: () => Promise<void>,
) {
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Unlisten[] = [];
    const dispose = () => {
      for (const unlisten of unlisteners.splice(0)) void remove(unlisten);
    };
    void (async () => {
      try {
        for (const subscribe of subscriptions()) {
          const unlisten = await subscribe();
          if (cancelled) return void remove(unlisten);
          unlisteners.push(unlisten);
        }
      } catch (reason) {
        dispose();
        if (!cancelled) onFailure(reason);
        return;
      }
      try {
        await onReady?.();
      } catch (reason) {
        if (!cancelled) onFailure(reason);
      }
    })();
    return () => {
      cancelled = true;
      dispose();
    };
    // Subscribing anew on every render would lose events in between.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
}
