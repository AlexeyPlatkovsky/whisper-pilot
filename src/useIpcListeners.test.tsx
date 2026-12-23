import { render, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { useIpcListeners, type IpcSubscription } from "./useIpcListeners";

function Harness(props: {
  subscriptions: IpcSubscription[];
  onFailure?: (reason: unknown) => void;
  onReady?: () => Promise<void>;
}) {
  useIpcListeners(() => props.subscriptions, props.onFailure, props.onReady);
  return null;
}

describe("useIpcListeners", () => {
  it("removes every listener on unmount and reports readiness once", async () => {
    const [first, second] = [vi.fn(), vi.fn()];
    const onReady = vi.fn(async () => {});
    const view = render(
      <Harness
        subscriptions={[async () => first, async () => second]}
        onReady={onReady}
      />,
    );
    await waitFor(() => expect(onReady).toHaveBeenCalledOnce());
    expect(first).not.toHaveBeenCalled();

    view.unmount();

    expect(first).toHaveBeenCalledOnce();
    expect(second).toHaveBeenCalledOnce();
  });

  it("removes a listener that is registered after the unmount", async () => {
    const unlisten = vi.fn();
    const next = vi.fn();
    let register: (unlisten: () => void) => void = () => {};
    const view = render(
      <Harness
        subscriptions={[
          () => new Promise((resolve) => (register = resolve)),
          next,
        ]}
      />,
    );

    view.unmount();
    register(unlisten);

    await waitFor(() => expect(unlisten).toHaveBeenCalledOnce());
    expect(next).not.toHaveBeenCalled();
  });

  it("removes the others and reports it when one cannot be registered", async () => {
    const unlisten = vi.fn();
    const onFailure = vi.fn();
    const reason = new Error("no bridge");
    render(
      <Harness
        subscriptions={[async () => unlisten, () => Promise.reject(reason)]}
        onFailure={onFailure}
      />,
    );

    await waitFor(() => expect(onFailure).toHaveBeenCalledWith(reason));
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it("keeps the listeners when only the query after them fails", async () => {
    const unlisten = vi.fn();
    const onFailure = vi.fn();
    render(
      <Harness
        subscriptions={[async () => unlisten]}
        onFailure={onFailure}
        onReady={() => Promise.reject(new Error("busy"))}
      />,
    );

    await waitFor(() => expect(onFailure).toHaveBeenCalledOnce());
    expect(unlisten).not.toHaveBeenCalled();
  });
});

it("removes a listener that Tauri does not know yet a moment later", async () => {
  vi.useFakeTimers();
  const unlisten = vi
    .fn<() => Promise<void>>()
    .mockRejectedValueOnce(new TypeError("listeners[eventId] is undefined"))
    .mockResolvedValue();
  const { unmount } = render(
    <Harness subscriptions={[async () => unlisten]} />,
  );
  unmount();
  await vi.advanceTimersByTimeAsync(0);
  expect(unlisten).toHaveBeenCalledTimes(1);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(unlisten).toHaveBeenCalledTimes(2);
  vi.useRealTimers();
});
