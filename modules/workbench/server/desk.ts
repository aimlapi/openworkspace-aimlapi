import type { JsonSchema } from "@open-workspace/core/capability";
import type { ExecutionContext } from "@open-workspace/core/context";
import { deskBackdrops, MAX_DESK_WIDGETS, WIDGET_ID, widgetSizes, type Desk, type DeskBackdrop, type DeskWidget, type WidgetDeclaration, type WidgetSize } from "@open-workspace/core/desk";
import { isWorkspaceError, WorkspaceError } from "@open-workspace/core/errors";
import type { EventDefinition } from "@open-workspace/core/event";
import type { Capability } from "@open-workspace/server-core/capabilities";
import type { ConfigurationService } from "@open-workspace/server-core/config/service";
import type { ServerConfigDefinition } from "@open-workspace/server-core/config/values";
import type { Events } from "@open-workspace/server-core/events";
import { deskSettingTranslations } from "./desk-settings.translations.ts";
import { deskTemplates } from "./desk-templates.ts";

/*
 * The desk (decision 0141): which widgets a person has on their Workbench, in which order and size. The arrangement is
 * a personal setting, kept for each organization apart, since its apps differ. The settings' version refuses a change
 * made to an older desk, and their history is what `workbench.desk.restore` returns to.
 */

export const DESK = "workbench.desk";
const KEY = "workbench.desk.widgets";

/** What everyone starts with. */
export const defaultDesk: readonly DeskWidget[] = deskTemplates[0].widgets;

/** What is stored: the list alone while the desk looks as everyone's does, as desks were saved at first. */
type Arrangement = Pick<Desk, "widgets" | "backdrop" | "glass">;

function parseBackdrop(value: unknown): DeskBackdrop {
  if (!deskBackdrops.includes(value as DeskBackdrop)) throw new WorkspaceError("invalid_input", `The backdrop is one of ${deskBackdrops.join(", ")}.`);
  return value as DeskBackdrop;
}
function parseArrangement(value: unknown): Arrangement {
  const kept: Partial<Arrangement> | null = Array.isArray(value) ? { widgets: value } : value as Partial<Arrangement> | null;
  return { widgets: parse(kept?.widgets), backdrop: parseBackdrop(kept?.backdrop ?? "calm"), glass: kept?.glass === true };
}
const written = ({ widgets, backdrop, glass }: Arrangement) => JSON.stringify(backdrop === "calm" && !glass ? widgets : { widgets, backdrop, ...(glass && { glass }) });

function parse(value: unknown): DeskWidget[] {
  const refuse = (reason: string): never => { throw new WorkspaceError("invalid_input", reason); };
  if (!Array.isArray(value)) return refuse("A desk is a list of widgets.");
  if (value.length > MAX_DESK_WIDGETS) refuse(`A desk holds at most ${MAX_DESK_WIDGETS} widgets.`);
  const seen = new Set<string>();
  return value.map((entry: Partial<DeskWidget> | null) => {
    const { widget, size } = entry ?? {};
    if (typeof widget !== "string" || !WIDGET_ID.test(widget)) return refuse("Each widget is named by its id, <module>.<name>.");
    if (!widgetSizes.includes(size as WidgetSize)) return refuse(`The size of ${widget} is one of ${widgetSizes.join(", ")}.`);
    if (seen.has(widget)) refuse(`${widget} is on the desk twice.`);
    seen.add(widget);
    return { widget, size: size as WidgetSize };
  });
}

export const deskSetting: ServerConfigDefinition = {
  key: KEY, version: 1, type: "string", scopes: ["user"], effect: "live", retainResetVersion: true,
  label: "Workbench desk",
  description: "The widgets on a person's Workbench in their order, each with its size, and the picture behind them, as JSON. Unset, the person has the default desk.",
  translations: deskSettingTranslations,
  normalize(value) {
    let desk: unknown;
    try {
      desk = JSON.parse(String(value));
    } catch {
      throw new WorkspaceError("invalid_input", KEY + " is not valid JSON.");
    }
    return written(parseArrangement(desk));
  },
};

export const deskChanged: EventDefinition = {
  type: "workbench.desk.changed", version: 1, resource: DESK, audience: "actor", flowSubjectRead: true,
  description: "You, or your agent for you, added, removed, moved or resized a widget on your Workbench, or changed what it stands on. Read the desk with workbench.desk.get.",
  data: { type: "object", additionalProperties: false, required: ["version"], properties: {
    version: { type: "integer", description: "The desk's version after the change." },
  } },
};

const sizeSchema: JsonSchema = { type: "string", enum: [...widgetSizes], description: "In cells of a six-column grid: icon 1×1, small 2×2, medium 4×2, large 4×4, xlarge 6×4." };
const widgetsSchema: JsonSchema = {
  type: "array", maxItems: MAX_DESK_WIDGETS, description: "The widgets in their order. Each takes the first free place on the grid.",
  items: { type: "object", additionalProperties: false, required: ["widget", "size"], properties: {
    widget: { type: "string", pattern: WIDGET_ID.source, description: "The widget's id, <module>.<name>, from available." }, size: sizeSchema,
  } },
};
const version: JsonSchema = { type: "integer", minimum: 0, description: "The version workbench.desk.get answered with." };
const backdropSchema: JsonSchema = { type: "string", enum: [...deskBackdrops], description: "What the desk stands on: calm is the interface's own quiet background, the others are pale pictures of landscapes." };
const glassSchema: JsonSchema = { type: "boolean", description: "Whether the cards let a picture behind them shine through, blurred. It shows nothing on calm." };
const output: JsonSchema = {
  type: "object", additionalProperties: false, required: ["widgets", "version", "isDefault", "backdrop", "glass", "available", "templates"],
  properties: {
    widgets: widgetsSchema, backdrop: backdropSchema, glass: glassSchema,
    version: { type: "integer", description: "Give it back as expectedVersion with a change." },
    isDefault: { type: "boolean", description: "Whether the desk is the default one." },
    available: {
      type: "array", description: "The widgets that can be on the desk now. One on the desk and not here belongs to an app that is off or gone, and is kept without being shown.",
      items: { type: "object", additionalProperties: false, required: ["id", "label", "description", "sizes", "first"], properties: {
        id: { type: "string" }, label: { type: "string" }, description: { type: "string" },
        sizes: { type: "array", items: sizeSchema }, first: sizeSchema,
        general: { type: "boolean", description: "Listed apart from the widgets that show one app." },
      } },
    },
    templates: {
      type: "array", description: "Desks to start from, each for one way of working. Give the widgets of one to workbench.desk.update to take it. The first is the default desk.",
      items: { type: "object", additionalProperties: false, required: ["id", "label", "description", "widgets"], properties: {
        id: { type: "string" }, label: { type: "string" }, description: { type: "string" }, widgets: widgetsSchema,
      } },
    },
  },
};

interface Dependencies {
  configuration: ConfigurationService;
  events: Pick<Events, "publish">;
  /** What the loaded modules declare, each with its module. */
  widgets: readonly { module: string; widget: WidgetDeclaration }[];
}

export function deskCapabilities({ configuration, events, widgets }: Dependencies): Capability[] {
  const declared = new Map(widgets.map(({ widget }) => [widget.id, widget]));

  function owner({ actor, workspace }: ExecutionContext) {
    if (actor.kind !== "person") throw new WorkspaceError("forbidden", "A desk belongs to a person.");
    // A personal setting otherwise follows the same account from one organization to the next.
    return { organization: workspace, user: JSON.stringify([workspace, actor.id]) };
  }

  async function read(context: ExecutionContext): Promise<Desk> {
    const at = owner(context);
    const [stored, off] = await Promise.all([
      configuration.stored(KEY, "user", at),
      configuration.value<string[]>("workspace.servicesOff", { organization: context.workspace }),
    ]);
    const own = stored.value === undefined ? undefined : parseArrangement(JSON.parse(String(stored.value)));
    const known = (list: readonly DeskWidget[]) => list.filter(({ widget }) => declared.has(widget));
    const available = widgets.filter(({ module }) => !off?.includes(module)).map(({ widget }) => ({ ...widget, sizes: [...widget.sizes] }));
    const offered = new Set(available.map(({ id }) => id));
    return {
      backdrop: own?.backdrop ?? "calm", glass: own?.glass ?? false,
      templates: deskTemplates.map(template => ({ ...template, widgets: template.widgets.filter(({ widget }) => offered.has(widget)) })).filter(({ widgets }) => widgets.length > 0),
      widgets: (own?.widgets ?? known(defaultDesk)).map(({ widget, size }) => {
        const declaration = declared.get(widget);
        return { widget, size: !declaration || declaration.sizes.includes(size) ? size : declaration.first };
      }),
      version: stored.version, isDefault: !own,
      available,
    };
  }

  async function save(context: ExecutionContext, value: Arrangement | undefined, expectedVersion: number) {
    const at = owner(context);
    try {
      await configuration.change(KEY, "user", at, {
        value: value && written(value), expectedVersion, actor: context.actor.id,
        afterWrite: async ({ version }) => { await events.publish(context, deskChanged.type, { version }, { subject: context.actor.id }); },
      }, context);
    } catch (error) {
      if (!isWorkspaceError(error) || error.code !== "conflict") throw error;
      throw new WorkspaceError("conflict", "The desk was changed since it was read, in another window or by an agent.", {
        detail: { version: (await configuration.stored(KEY, "user", at)).version },
        hint: "Read it again with `workbench.desk.get` and make the change to that desk.", hintCapabilities: ["workbench.desk.get"],
      });
    }
    return read(context);
  }

  const same = (left: DeskWidget[], right: DeskWidget[]) => JSON.stringify(left) === JSON.stringify(right);
  const base = { version: 1, module: "workbench", execution: "inline", openWorld: false, idempotent: true, channels: ["http", "mcp", "cli", "automation"], output } as const;
  const write = { ...base, kind: "command", effect: "write", requires: { scopes: ["write"] } } as const;

  return [{
    definition: {
      ...base, id: "workbench.desk.get", kind: "query", effect: "none", requires: { scopes: ["read"] }, acts: [{ act: "read", resource: DESK }],
      description: "Reads the caller's own Workbench desk in this organization: the widgets on it in their order with their sizes, what it stands on, the desk's version, the widgets that can be added with the sizes each offers, and the desks to start from. It holds no content of the apps.",
      input: { type: "object", additionalProperties: false, properties: {} },
    },
    run: (_input, context) => read(context),
  }, {
    definition: {
      ...write, id: "workbench.desk.update", acts: [{ act: "edit", resource: DESK, undo: "workbench.desk.restore" }],
      description: "Replaces the arrangement of the caller's own Workbench desk: give every widget that should be on it, in order, each with its size. Leaving one out removes it from the desk and touches nothing in its app. The backdrop and the glass stay unless they are given. Needs the version the desk was read at, and answers with the new desk. workbench.desk.restore goes back.",
      input: { type: "object", additionalProperties: false, required: ["widgets", "expectedVersion"], properties: { widgets: widgetsSchema, backdrop: backdropSchema, glass: glassSchema, expectedVersion: version } },
    },
    async run(input, context) {
      const { expectedVersion } = input as { expectedVersion: number };
      const wanted = parse(input.widgets);
      const current = await read(context);
      const backdrop = input.backdrop === undefined ? current.backdrop : parseBackdrop(input.backdrop);
      const glass = input.glass === undefined ? current.glass : input.glass === true;
      if (!current.isDefault && backdrop === current.backdrop && glass === current.glass && same(wanted, current.widgets)) return current;
      const kept = new Set(current.widgets.map(({ widget }) => widget));
      for (const { widget, size } of wanted) {
        const declaration = declared.get(widget);
        if (declaration && !declaration.sizes.includes(size)) {
          throw new WorkspaceError("invalid_input", `${widget} has no ${size} size. It offers ${declaration.sizes.join(", ")}.`);
        }
        // One whose module this server no longer has keeps its place until the module is back.
        if (!declaration && !kept.has(widget)) {
          throw new WorkspaceError("invalid_input", `There is no widget ${widget} here.`, {
            hint: "`workbench.desk.get` lists the widgets there are.", hintCapabilities: ["workbench.desk.get"],
          });
        }
      }
      return save(context, { widgets: wanted, backdrop, glass }, expectedVersion);
    },
  }, {
    definition: {
      ...write, id: "workbench.desk.restore", acts: [{ act: "restore", resource: DESK }],
      description: "Takes the caller's own Workbench desk back to an earlier version of it, or to the default with version 0. Reverses workbench.desk.update when given the version that desk had before. Needs the current version, and answers with the restored desk under a new version.",
      input: { type: "object", additionalProperties: false, required: ["version", "expectedVersion"], properties: {
        version: { type: "integer", minimum: 0, description: "The version to go back to. 0 is the default desk." }, expectedVersion: version,
      } },
    },
    async run(input, context) {
      const { version: to, expectedVersion } = input as { version: number; expectedVersion: number };
      const current = await read(context);
      if (to === current.version || (to === 0 && current.isDefault)) return current;
      if (to === 0) return save(context, undefined, expectedVersion);
      const earlier = (await configuration.history(KEY, "user", owner(context))).find(entry => entry.version === to);
      if (!earlier) throw new WorkspaceError("not_found", `The desk had no version ${to}.`);
      return save(context, earlier.value === undefined ? undefined : parseArrangement(JSON.parse(String(earlier.value))), expectedVersion);
    },
  }];
}
