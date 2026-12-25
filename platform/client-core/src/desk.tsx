import type { WidgetDeclaration, WidgetSize } from "@open-workspace/core/desk";
import { Component, useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { apps, messagesOf } from "./apps";
import { translateText, useT, type Locale } from "./i18n";
import { useLiveEvents } from "./live";
import { Button } from "./ui/Button";
import { LoadingBar } from "./ui/LoadingBar";
import "./desk.css";

/*
 * What the widgets of the Workbench desk are built from (decision 0141). A module declares its widgets on the server
 * and draws them here, through `AppManifest.widgets`; the desk owns the frame around each: its place, size, surface,
 * menu and handles. A widget reads its own data as its person and shows its own waiting, empty and failed states.
 */

export const widgetSource = (id: string) => apps().find(app => app.widgets?.[id]);

/** A widget's name or description: English from its declaration, translated in its app's messages. */
export function widgetText({ id, label, description }: WidgetDeclaration, field: "label" | "description", locale: Locale) {
  const app = widgetSource(id);
  const name = id.slice(id.indexOf(".") + 1);
  return translateText(`${app ? messagesOf(app) : id.split(".")[0]}.widget.${name}.${field}`, field === "label" ? label : description, locale);
}

/** The time, on the minute: what a widget says about now stays true while the page is left open. */
export function useMinute() {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const next = window.setTimeout(() => setNow(Date.now()), 60000 - Date.now() % 60000 + 20);
    const shown = () => { if (!document.hidden) setNow(Date.now()); };
    document.addEventListener("visibilitychange", shown);
    return () => { window.clearTimeout(next); document.removeEventListener("visibilitychange", shown); };
  }, [now]);
  return now;
}

const OLD = 120000;

/**
 * What a widget shows, read again when `load` changes, when one of the events comes, and when the person returns to a
 * page left for two minutes. The last answer stays while a newer one is on its way, and when it does not come.
 * With `sample`, as in the dialog for adding, nothing is asked.
 */
export function useWidgetData<T>(load: (signal: AbortSignal) => Promise<T>, { events = [], sample }: { events?: string[]; sample?: T } = {}) {
  const [state, setState] = useState<{ data?: T; failed?: boolean }>({});
  const [turn, setTurn] = useState(0);
  const read = useRef(0);
  const again = useCallback(() => setTurn(value => value + 1), []);
  const still = sample !== undefined;
  useEffect(() => {
    if (still) return;
    const controller = new AbortController();
    read.current = Date.now();
    load(controller.signal).then(data => {
      if (!controller.signal.aborted) setState({ data });
    }, () => {
      if (!controller.signal.aborted) setState(current => ({ ...current, failed: true }));
    });
    return () => controller.abort();
  }, [load, turn, still]);
  const soon = useRef<number>(undefined);
  useLiveEvents(still ? [] : events, () => {
    window.clearTimeout(soon.current);
    soon.current = window.setTimeout(again, 200);
  }, again);
  useEffect(() => {
    const shown = () => { if (!document.hidden && Date.now() - read.current >= OLD) again(); };
    if (!still) document.addEventListener("visibilitychange", shown);
    return () => { window.clearTimeout(soon.current); document.removeEventListener("visibilitychange", shown); };
  }, [again, still]);
  return {
    data: still ? sample : state.data,
    failed: !still && state.data === undefined && !!state.failed,
    retry: () => { setState({}); again(); },
  };
}

/** In place of a widget's drawing while its first answer is on its way, or when it did not come. */
export function WidgetWaiting({ failed, retry }: { failed: boolean; retry(): void }) {
  const t = useT();
  if (!failed) return <LoadingBar/>;
  return <div className="ow-widget-problem" role="status">
    <p>{t("workspace.widget.failed")}</p>
    <Button size="sm" onClick={retry}>{t("workspace.tryAgain")}</Button>
  </div>;
}

/** Keeps a widget that breaks from taking the desk with it. */
export class WidgetBoundary extends Component<{ size: WidgetSize; children: ReactNode }, { broken: boolean }> {
  state = { broken: false };
  static getDerivedStateFromError() { return { broken: true }; }
  componentDidUpdate(previous: { size: WidgetSize }) {
    if (this.state.broken && previous.size !== this.props.size) this.setState({ broken: false });
  }
  render() {
    return this.state.broken ? <WidgetWaiting failed retry={() => this.setState({ broken: false })}/> : this.props.children;
  }
}
