import { useEffect } from "react";

type Unlisten = () => void;
export type IpcSubscription = () => Promise<Unlisten>;

/** Keeps the subscriptions for as long as the component is mounted. They are
 * made in order, and `onReady` runs after the last one. When one fails, all of
 * them are removed. The first render's callbacks are the ones that are used. */
export function useIpcListeners(
  subscriptions: () => IpcSubscription[],
  onFailure: (reason: unknown) => void = () => {},
  onReady?: () => Promise<void>,
) {
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Unlisten[] = [];
    const dispose = () => {
      for (const unlisten of unlisteners.splice(0)) unlisten();
    };
    void (async () => {
      try {
        for (const subscribe of subscriptions()) {
          const unlisten = await subscribe();
          if (cancelled) return unlisten();
          unlisteners.push(unlisten);
        }
        await onReady?.();
      } catch (reason) {
        dispose();
        if (!cancelled) onFailure(reason);
      }
    })();
    return () => {
      cancelled = true;
      dispose();
    };
  }, []);
}
