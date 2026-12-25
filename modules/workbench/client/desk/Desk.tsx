import { widgetSource, widgetText } from "@open-workspace/client-core/desk";
import { useLocale, useT } from "@open-workspace/client-core/i18n";
import { displayDate } from "@open-workspace/client-core/model";
import { Button } from "@open-workspace/client-core/ui/Button";
import { ArrowDown, ArrowUp, Check, Ellipsis, History, LayoutGrid, Pencil, Plus, X } from "@open-workspace/client-core/ui/icons";
import { LoadingBar } from "@open-workspace/client-core/ui/LoadingBar";
import { Menu, type MenuEntry } from "@open-workspace/client-core/ui/Menu";
import { Snackbar } from "@open-workspace/client-core/ui/Snackbar";
import type { DeskWidget, WidgetDeclaration, WidgetSize } from "@open-workspace/core/desk";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent, type RefObject } from "react";
import { Entry, useWaitingForMe } from "../Entry";
import { AddWidget } from "./AddWidget";
import { moved, place, resized, withHidden } from "./layout";
import { Shape, spanStyle, WidgetBody } from "./Tile";
import { useDesk } from "./useDesk";
import { useDrag, type Grid } from "./useDrag";
import "./desk.css";

/** Six columns, four where the page is narrow, and on a phone smaller square cells. */
function useGrid(board: RefObject<HTMLElement | null>): Grid & { compact: boolean } | undefined {
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const element = board.current!;
    const measure = () => setWidth(element.clientWidth);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [board]);
  return useMemo(() => {
    if (!width) return undefined;
    const columns = width >= 940 ? 6 : 4;
    const compact = width < 560;
    const gap = compact ? 10 : 14;
    const cell = (width - gap * (columns - 1)) / columns;
    return { columns, compact, gap, cell, row: compact ? cell : 92 };
  }, [width]);
}

export default function Desk({ requests, groups }: { requests: boolean; groups: boolean }) {
  const t = useT();
  const waiting = useWaitingForMe(requests, groups);
  const locale = useLocale();
  const [editing, setEditing] = useState(false);
  const [adding, setAdding] = useState(false);
  const [note, setNote] = useState<{ text: string; undo?: DeskWidget[] }>();
  const [spoken, setSpoken] = useState("");
  const board = useRef<HTMLDivElement>(null);
  const editButton = useRef<HTMLButtonElement>(null);
  const focusNext = useRef<string>(undefined);
  const { desk, set, reset, hold, retry } = useDesk(problem => setNote({ text: t(problem === "changed" ? "workbench.desk.changed" : "workbench.desk.unsaved") }));
  const grid = useGrid(board);

  const known = useMemo(() => new Map((desk?.available ?? []).filter(({ id }) => widgetSource(id)).map(widget => [widget.id, widget])), [desk?.available]);
  const isShown = (id: string) => known.has(id);
  const shown = useMemo(() => (desk?.widgets ?? []).filter(({ widget }) => known.has(widget)), [desk?.widgets, known]);
  const name = (id: string) => widgetText(known.get(id)!, "label", locale);
  // An older offer to undo would take this change back too, so it goes.
  const change = (widgets: DeskWidget[]) => { setNote(undefined); set(withHidden(desk!.widgets, widgets, isShown)); };

  const { held, start } = useDrag({ board, editing, grid, widgets: shown, hold, drop: change, sizesOf: id => known.get(id)!.sizes });
  const current = held?.widgets ?? shown;
  const plus = { widget: "+", size: "small" as const };
  const columns = grid?.columns ?? 6;
  const { places, rows } = place(editing ? [...current, plus] : current, columns);

  useEffect(() => {
    if (!note) return;
    const timer = window.setTimeout(() => setNote(undefined), note.undo ? 9000 : 6000);
    return () => window.clearTimeout(timer);
  }, [note]);
  useEffect(() => {
    const id = focusNext.current;
    if (id === undefined) return;
    focusNext.current = undefined;
    (board.current?.querySelector<HTMLElement>(`[data-widget="${id}"]`) ?? editButton.current)?.focus();
  });

  function moveTo(id: string, index: number) {
    if (index < 0 || index >= shown.length) return;
    change(moved(shown, id, index));
    setSpoken(t("workbench.desk.moved", { widget: name(id), position: index + 1, count: shown.length }));
  }
  function size(id: string, next: WidgetSize) {
    change(resized(shown, id, next));
    setSpoken(t("workbench.desk.sized", { widget: name(id), size: t(`workbench.desk.size.${next}`) }));
  }
  function remove(id: string) {
    const index = shown.findIndex(({ widget }) => widget === id);
    const before = desk!.widgets;
    change(shown.filter(({ widget }) => widget !== id));
    focusNext.current = editing ? (shown[index + 1] ?? shown[index - 1])?.widget ?? "" : "";
    setNote({ text: t("workbench.desk.removed", { widget: name(id) }), undo: before });
  }
  function restoreDefault() {
    const before = desk!.widgets;
    reset();
    setNote({ text: t("workbench.desk.restored"), undo: before });
  }
  function keys(event: KeyboardEvent, { widget, size: now }: DeskWidget) {
    if (!editing || event.target !== event.currentTarget || event.metaKey || event.ctrlKey || event.altKey) return;
    const index = shown.findIndex(entry => entry.widget === widget);
    const ahead = getComputedStyle(event.currentTarget).direction === "rtl" ? "ArrowLeft" : "ArrowRight";
    const back = ahead === "ArrowLeft" ? "ArrowRight" : "ArrowLeft";
    const { sizes } = known.get(widget)!;
    const step = (by: number) => { const next = sizes[sizes.indexOf(now) + by]; if (next) size(widget, next); };
    if (event.key === ahead || event.key === "ArrowDown") moveTo(widget, index + 1);
    else if (event.key === back || event.key === "ArrowUp") moveTo(widget, index - 1);
    else if (event.key === "+" || event.key === "=") step(1);
    else if (event.key === "-") step(-1);
    else if (event.key === "Delete" || event.key === "Backspace") remove(widget);
    else return;
    event.preventDefault();
  }
  function entries({ widget, size: now }: DeskWidget, declaration: WidgetDeclaration): MenuEntry[] {
    const index = shown.findIndex(entry => entry.widget === widget);
    return [
      ...declaration.sizes.map(each => ({
        id: each, checked: each === now, onSelect: () => size(widget, each),
        label: <span className="wd-size"><Shape size={each} columns={columns}/>{t(`workbench.desk.size.${each}`)}</span>,
      })),
      { id: "sizes", separator: true as const },
      { id: "earlier", label: t("workbench.desk.earlier"), icon: ArrowUp, disabled: index === 0, onSelect: () => moveTo(widget, index - 1) },
      { id: "later", label: t("workbench.desk.later"), icon: ArrowDown, disabled: index === shown.length - 1, onSelect: () => moveTo(widget, index + 1) },
      { id: "order", separator: true as const },
      ...(editing ? [] : [{ id: "edit", label: t("workbench.desk.edit"), icon: Pencil, onSelect: () => setEditing(true) }]),
      { id: "remove", label: t("workbench.desk.remove"), icon: X, danger: true, onSelect: () => remove(widget) },
    ];
  }

  return <main className="wd" aria-label={t("workbench.desk.title")} onKeyDown={event => {
    if (event.key === "Escape" && editing && !event.defaultPrevented && event.currentTarget.contains(event.target as Node)) {
      setEditing(false);
      editButton.current?.focus();
    }
  }}>
    <header className="wd-head">
      <h1>{t("workbench.desk.title")}</h1>
      <time>{displayDate(Date.now(), locale, { month: "long", day: "numeric", weekday: "long" })}</time>
      <div className="wd-actions">
        {!editing && <>
          <Entry to="statistics"/>
          <Entry to="management" from="desk" waiting={waiting}/>
        </>}
        {desk && editing && <>
          <Button icon={History} disabled={desk.isDefault} onClick={restoreDefault}>{t("workbench.desk.reset")}</Button>
          <Button icon={Plus} variant="tonal" className="wd-add" onClick={() => setAdding(true)}>{t("workbench.desk.add")}</Button>
        </>}
        {desk && <Button ref={editButton} icon={editing ? Check : LayoutGrid} variant={editing ? "filled" : "tonal"}
          aria-pressed={editing} onClick={() => setEditing(value => !value)}>{t(editing ? "workbench.desk.done" : "workbench.desk.edit")}</Button>}
      </div>
    </header>
    {desk === undefined && <LoadingBar label={t("workbench.loading")}/>}
    {desk === null && <div className="wd-empty" role="alert">
      <p>{t("workbench.desk.unread")}</p>
      <Button variant="tonal" onClick={retry}>{t("workspace.tryAgain")}</Button>
    </div>}
    <p id="wd-help" hidden>{t("workbench.desk.help")}</p>
    <div ref={board} className="wd-board" data-compact={grid?.compact || undefined} data-editing={editing || undefined} data-holding={held?.mode}
      style={{ "--columns": columns, "--rows": rows, "--gap": (grid?.gap ?? 14) + "px" } as CSSProperties}>
      {grid && desk && <>
        {editing && <div className="wd-lanes" aria-hidden>{Array.from({ length: columns }, (_, index) => <i key={index}/>)}</div>}
        {shown.map(entry => {
          const { widget } = entry;
          const at = current.find(item => item.widget === widget)!;
          const mine = held?.id === widget;
          const label = name(widget);
          return <article key={widget} className="wd-tile" data-widget={widget} data-size={at.size} data-held={mine ? held.mode : undefined}
            aria-label={label} aria-describedby={editing ? "wd-help" : undefined} tabIndex={editing ? 0 : undefined}
            style={{ ...spanStyle(places.get(widget)!), ...(mine && held.at && { "--px": held.at.x + "px", "--py": held.at.y + "px" }) } as CSSProperties}
            onKeyDown={event => keys(event, entry)}
            onPointerDown={event => { if (editing && !(event.target as Element).closest("button")) start(event, widget, "move"); }}
            onContextMenu={event => { if (editing) event.preventDefault(); }}>
            <div className="wd-body" inert={editing}>
              <WidgetBody id={widget} size={at.size} columns={columns} compact={grid.compact}/>
            </div>
            {editing && <button type="button" className="wd-remove" onClick={() => remove(widget)}
              aria-label={t("workbench.desk.removeOne", { widget: label })} title={t("workbench.desk.remove")}><i><X size={16} aria-hidden/></i></button>}
            <Menu trigger={<i><Ellipsis size={20} aria-hidden/></i>} triggerLabel={t("workbench.desk.options", { widget: label })}
              triggerClassName="wd-more" entries={entries(entry, known.get(widget)!)}/>
            {editing && known.get(widget)!.sizes.length > 1 &&
              <span className="wd-corner" aria-hidden onPointerDown={event => { event.stopPropagation(); start(event, widget, "size"); }}/>}
            {mine && held.mode === "size" && <span className="wd-badge" aria-hidden>{t(`workbench.desk.size.${at.size}`)}</span>}
          </article>;
        })}
        {editing && <button type="button" className="wd-tile wd-plus" style={spanStyle(places.get(plus.widget)!)} onClick={() => setAdding(true)}>
          <Plus size={24} aria-hidden/>{t("workbench.desk.add")}
        </button>}
        {!editing && !shown.length && <div className="wd-empty">
          <p>{t("workbench.desk.empty")}</p>
          <Button variant="tonal" icon={Plus} onClick={() => setAdding(true)}>{t("workbench.desk.add")}</Button>
        </div>}
      </>}
    </div>
    {desk && grid && adding && <AddWidget desk={shown} widgets={[...known.values()]} grid={grid} close={() => setAdding(false)} choose={(id, next) => {
      const already = shown.some(({ widget }) => widget === id);
      change(already ? resized(shown, id, next) : [...shown, { widget: id, size: next }]);
      setAdding(false);
      focusNext.current = editing ? id : undefined;
      setNote({ text: t(already ? "workbench.desk.sized" : "workbench.desk.added", { widget: name(id), size: t(`workbench.desk.size.${next}`) }) });
      requestAnimationFrame(() => board.current?.querySelector(`[data-widget="${id}"]`)?.scrollIntoView({ block: "nearest" }));
    }}/>}
    <span className="sr-only" role="status" aria-live="polite">{spoken}</span>
    {note && <Snackbar className="wd-note" message={note.text} actionLabel={note.undo && t("workbench.desk.undo")} onAction={note.undo && (() => {
      set(note.undo!);
      setNote(undefined);
      editButton.current?.focus();
    })}/>}
  </main>;
}
