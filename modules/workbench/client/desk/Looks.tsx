import { widgetSource, widgetText } from "@open-workspace/client-core/desk";
import { translateText, useLocale, useT } from "@open-workspace/client-core/i18n";
import { Button } from "@open-workspace/client-core/ui/Button";
import { Dialog } from "@open-workspace/client-core/ui/Dialog";
import { Switch } from "@open-workspace/client-core/ui/Switch";
import { deskBackdrops, type DeskBackdrop, type DeskTemplate, type DeskWidget, type WidgetDeclaration } from "@open-workspace/core/desk";
import { useLayoutEffect, useState, type CSSProperties } from "react";
import { Backdrop, Glass, picture } from "./Backdrop";
import { place, type Columns } from "./layout";
import { appColor, spanStyle, WidgetBody } from "./Tile";
import type { Grid } from "./useDrag";

const same = (left: readonly DeskWidget[], right: readonly DeskWidget[]) => left.length === right.length && left.every(({ widget, size }, index) => widget === right[index].widget && size === right[index].size);

/** The arrangement as a small plan: every widget in its place, by its app's color and icon. */
function Plan({ widgets, columns }: { widgets: DeskWidget[]; columns: Columns }) {
  const { places, rows } = place(widgets, columns);
  return <span className="wd-plan" aria-hidden style={{ gridTemplate: `repeat(${rows}, 1fr) / repeat(${columns}, 1fr)`, aspectRatio: `${columns * 20} / ${rows * 11}` }}>
    {widgets.map(({ widget }) => {
      const { x, y, w, h } = places.get(widget)!;
      const app = widgetSource(widget)!;
      const Icon = app.widgets![widget].icon ?? app.icon;
      return <i key={widget} style={{ ...appColor(widget), gridArea: `${y + 1} / ${x + 1} / span ${h} / span ${w}` }}><Icon size={14}/></i>;
    })}
  </span>;
}

/** The desks to start from and what a desk can stand on, seen on a whole desk of sample content before either is taken. */
export function Looks({ now, templates, known, grid, close, choose }: {
  now: { widgets: DeskWidget[]; backdrop: DeskBackdrop; glass: boolean }; templates: DeskTemplate[]; known: ReadonlyMap<string, WidgetDeclaration>; grid: Grid & { compact: boolean };
  close(): void; choose(look: { template?: DeskTemplate; backdrop: DeskBackdrop; glass: boolean }): void;
}) {
  const t = useT();
  const locale = useLocale();
  // A widget whose app is off is not promised.
  const offers = templates.map(template => ({ template, widgets: template.widgets.filter(({ widget }) => known.has(widget)) })).filter(({ widgets }) => widgets.length);
  const present = offers.find(({ widgets }) => same(widgets, now.widgets));
  const [chosen, setChosen] = useState<string>(present?.template.id ?? "mine");
  const [backdrop, setBackdrop] = useState(now.backdrop);
  const [glass, setGlass] = useState(now.glass);
  const offer = offers.find(({ template }) => template.id === chosen);
  const widgets = offer?.widgets ?? now.widgets;
  const [stage, setStage] = useState<HTMLElement | null>(null);
  const [room, setRoom] = useState<[number, number]>();
  useLayoutEffect(() => {
    if (!stage) return;
    const observer = new ResizeObserver(() => setRoom([stage.clientWidth, stage.clientHeight]));
    observer.observe(stage);
    return () => observer.disconnect();
  }, [stage]);
  const { compact } = grid;
  const pad = compact ? 12 : 24;
  const columns: Columns = compact ? 4 : 6;
  const width = compact ? 366 : 1236;
  const gap = compact ? 10 : 14;
  const { places, rows } = place(widgets, columns);
  const row = compact ? (width - 3 * gap) / 4 : 92;
  const height = rows * (row + gap) - gap;
  // Wide enough to be read, and cut at the foot like any page that goes on.
  const scale = room ? Math.min((room[0] - 2 * pad) / width, 1) : 1;
  const name = (id: string, field: "label" | "description", text: string) => translateText(`workbench.template.${id}.${field}`, text, locale);
  const label = offer ? name(offer.template.id, "label", offer.template.label) : t("workbench.desk.mine");
  const unchanged = backdrop === now.backdrop && glass === now.glass && (!offer || same(offer.widgets, now.widgets));
  const url = picture(backdrop);
  return <Dialog open onOpenChange={open => { if (!open) close(); }} className="wd-looks" title={t("workbench.desk.looks")} closeLabel={t("workspace.close")}
    actions={<Button variant="filled" disabled={unchanged} onClick={() => choose({ template: offer?.template, backdrop, glass })}>{t(unchanged ? "workbench.desk.inUse" : "workbench.desk.use")}</Button>}>
    <fieldset className="wd-templates">
      <legend>{t("workbench.desk.templates")}</legend>
      {!present && <label className="wd-template">
        <input type="radio" name="wd-template" checked={chosen === "mine"} onChange={() => setChosen("mine")}/>
        <Plan widgets={now.widgets} columns={6}/><span><b>{t("workbench.desk.mine")}</b><small>{t("workbench.desk.mineText")}</small></span>
      </label>}
      {offers.map(({ template, widgets }) => <label key={template.id} className="wd-template">
        <input type="radio" name="wd-template" checked={chosen === template.id} onChange={() => setChosen(template.id)}/>
        <Plan widgets={widgets} columns={6}/><span><b>{name(template.id, "label", template.label)}</b><small>{name(template.id, "description", template.description)}</small></span>
      </label>)}
    </fieldset>
    <div className="wd-look">
      <div ref={setStage} className="wd-scene" data-picture={url ? "" : undefined} role="img"
        aria-label={t("workbench.desk.preview", { template: label, widgets: widgets.map(({ widget }) => widgetText(known.get(widget)!, "label", locale)).join(", ") })}>
        <Backdrop backdrop={backdrop}/>
        {room && <div key={chosen} className="wd-model" inert style={{ width: width * scale, height: height * scale }}>
          <div className="wd-board" data-compact={compact || undefined} data-picture={url ? "" : undefined}
            style={{ "--columns": columns, "--rows": rows, "--gap": gap + "px", width, scale,
              "--gw": room[0] / scale + "px", "--gh": room[1] / scale + "px", "--gx": pad / scale + "px", "--gy": pad / scale + "px" } as CSSProperties}>
            {widgets.map(({ widget, size }) => <div key={widget} className="wd-tile" data-size={size} style={{ ...appColor(widget), ...spanStyle(places.get(widget)!) }}>
              <div className="wd-body">{url && glass && <Glass backdrop={backdrop}/>}<WidgetBody id={widget} size={size} columns={columns} compact={compact} preview/></div>
            </div>)}
          </div>
        </div>}
      </div>
      <fieldset className="wd-backdrops">
        <legend>{t("workbench.desk.backdrop")}</legend>
        {deskBackdrops.map(each => <label key={each} title={t(`workbench.backdrop.${each}`)}>
          <input type="radio" name="wd-backdrop" checked={backdrop === each} onChange={() => setBackdrop(each)} aria-label={t(`workbench.backdrop.${each}`)}/>
          <i style={each === "calm" ? undefined : { backgroundImage: `url("${picture(each, "-thumb")}")` }}/>
        </label>)}
      </fieldset>
      <Switch className="wd-frost" checked={glass && !!url} disabled={!url} onCheckedChange={setGlass} label={<span>{t("workbench.desk.glass")}<small>{t(url ? "workbench.desk.glassText" : "workbench.desk.glassNone")}</small></span>}/>
    </div>
  </Dialog>;
}
