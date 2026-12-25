import { callCapability, CapabilityRefusal } from "@open-workspace/client-core/capabilities";
import { useLiveEvents } from "@open-workspace/client-core/live";
import type { Desk } from "@open-workspace/core/desk";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

/** What a person decides about their desk, saved together. */
export type DeskLook = Pick<Desk, "widgets" | "backdrop" | "glass">;
/** `changed`: another window or the person's agent was first, and the desk now shows theirs. */
export type DeskProblem = "changed" | "failed";

/**
 * The person's desk. A change shows at once and is saved behind it, one at a time and only the latest, so that quick
 * moves make few versions. A desk changed elsewhere is followed as it happens, except while a widget is held.
 */
export function useDesk(report: (problem: DeskProblem) => void) {
  const [desk, setDesk] = useState<Desk | null>();
  const [holding, setHolding] = useState(false);
  const now = useRef<{ saved?: Desk; want?: DeskLook | "default"; saving: boolean; held: boolean; seen: number; gone: boolean }>(
    { saving: false, held: false, seen: 0, gone: false });
  const tell = useRef(report);
  tell.current = report;

  const read = useCallback(async () => {
    const at = now.current;
    try {
      const saved = await callCapability<Desk>("workbench.desk.get", {});
      // What the person did meanwhile is newer than this answer, and its own save brings the next one.
      if (at.gone || at.saving || at.held) return;
      at.saved = saved;
      setDesk(saved);
    } catch {
      if (!at.gone) setDesk(current => current ?? null);
    }
  }, []);

  const save = useCallback(async () => {
    const at = now.current;
    if (at.saving) return;
    at.saving = true;
    let problem: DeskProblem | undefined;
    while (at.want && at.saved) {
      const want = at.want;
      const expectedVersion = at.saved.version;
      at.want = undefined;
      try {
        at.saved = want === "default"
          ? await callCapability<Desk>("workbench.desk.restore", { version: 0, expectedVersion })
          : await callCapability<Desk>("workbench.desk.update", { ...want, expectedVersion });
      } catch (error) {
        at.want = undefined;
        problem = error instanceof CapabilityRefusal && error.code === "conflict" ? "changed" : "failed";
      }
    }
    at.saving = false;
    if (at.gone) return;
    if (problem) {
      // A desk that could not be read again goes back to the last one that was saved.
      if (at.saved) setDesk(at.saved);
      tell.current(problem);
    }
    if (problem || at.seen > (at.saved?.version ?? 0)) await read();
    else if (at.saved && !at.held) setDesk(at.saved);
  }, [read]);

  useEffect(() => {
    const at = now.current;
    at.gone = false;
    void read();
    return () => { at.gone = true; };
  }, [read]);
  useLiveEvents(["workbench.desk.changed"], event => {
    const { version } = event.data as { version: number };
    const at = now.current;
    at.seen = version;
    if (!at.saving && !at.held && version !== at.saved?.version) void read();
  }, () => void read());

  return useMemo(() => ({
    desk, holding, retry: () => { setDesk(undefined); void read(); },
    set({ widgets, backdrop, glass }: DeskLook) {
      now.current.want = { widgets, backdrop, glass };
      setDesk(current => current && { ...current, widgets, backdrop, glass, isDefault: false });
      void save();
    },
    reset() {
      now.current.want = "default";
      void save();
    },
    /** While a widget is held, the desk under it stays as it is. */
    hold(held: boolean) {
      const at = now.current;
      at.held = held;
      setHolding(held);
      if (!held && !at.saving && !at.want && at.seen > (at.saved?.version ?? 0)) void read();
    },
  }), [desk, holding, read, save]);
}
