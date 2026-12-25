# Workbench

[Design](DESIGN.md) · [Acceptance](PLAN.md) · [Start page](../../docs/roadmap.md)

**Management responsibilities** opens `#/workbench?view=management`. Filter the resources you manage and follow a link to the original app. The side panel shows requests awaiting your response, group moderation and shared agents whose responsible member is inactive. Only callers with administrative access get a link to Admin.

The Workbench has three pages, each with quiet links to the others in its header. **My work**, `#/workbench?view=desk`, is a page of widgets each person arranges for themselves ([decision 0141](../../docs/decisions/0141-workbench-desk.md)). Choose **Edit layout** to drag widgets, pull a corner to change the size, add or remove them. Each widget's menu does the same without dragging. **Templates and background** offers seven desks to start from and eight backgrounds, shown on a whole desk before anything changes. Widgets are for working in: approve, reply, move a meeting or finish a to-do where it stands, with undo. Programs and the personal secretary use `workbench.desk.get`, `workbench.desk.update` and `workbench.desk.restore`. [How a module adds a widget](../../docs/guides/extending.md#a-widget-on-the-workbench-desk).

Workbench is an optional start page at `#/workbench`. An administrator can select it in Account → Start page for the organization or a group. Members can choose it in Settings when personal selection is allowed. Installing the module leaves current defaults and saved links intact.

**Statistics**, `#/workbench?view=statistics`, looks back and is the page `#/workbench` opens on until **My work** has the widgets that replace it. **My responsibilities**, `#/workbench?view=management`, lists what a person manages.

Statistics opens on this week. Switch to today, this month, the previous week or month, a rolling period or a custom range. Admin → Server → Work activity retention sets the available history for each organization. The default is 90 days. The other choices are 30, 180 and 365 days. Only periods that fit appear as options. Select a month on a longer chart to inspect individual dates. The six personal metrics cover completed tasks, scheduled starts, file activity, incoming and outgoing mail, conversations posted in and approval actions. Choose a category, a date or a linked project to inspect the records behind the numbers. Incomplete sources show a lower bound or an unavailable value.

Select a metric, an individual count or a date in a miniature chart to inspect its records in a side panel. Switch between counts in the panel or follow a record to the original app. If there are no completions, scheduled starts or posts in the period, the panel can still show up to three open tasks, upcoming events or unread conversations. Escape closes the panel and keeps your place.

Recent files use Drive's catalog thumbnails. The counters in Recent files and In progress open the records for files created and requests approved during the selected period.

The task distribution counts my tasks due in the selected dates, using their current state. This week and this month include upcoming due dates through the end of the period. Select Done, Pending or Overdue to inspect the tasks. An undated task still appears in Needs attention. Reopening a task changes its status while the earlier completion remains visible in history.

Open tasks, approval requests, upcoming events, running flows, groups and recent file shortcuts stay available when the period changes. [Workspace search](../../docs/ui/drive.md#searching-inside-files-across-the-workspace) finds readable content independently of the selected period. Open Advanced search in the header to browse by file type without typing a keyword. Matching names include visible Drive files and folders, groups, running flows, approvals and conversations. If workspace search is unavailable, the field searches titles in the loaded work. The responsibilities view filters the resources you manage. Each row opens its original item. Create work from its own section. An empty section names the action and a populated one keeps a compact control with the same accessible name. With a configured secretary, the inline prompt and report menu open the shared composer with an editable draft. Reports lead with verifiable outcomes, link supporting files separately and flag gaps for review.

| | |
| --- | --- |
| Requirements | HOME-001 to HOME-004, MOD-01, GLB-021 |
| Depends on | Core, client-core, server-core and intl |
| Today | The app and its start page registration are available. A card is omitted if the corresponding app is absent or disabled. **My work** has its grid, its saved arrangement, seven templates, seven pictures and the widgets of Notifications (decisions, statistics), Calendar (agenda, to-dos, focus time), Chat, Mail, the secretary, Drive, Projects and work rhythm, each used where it stands. |
| Next | Widgets for Meet and Flows, colleagues' time, a person's own picture, and the desk as the first view: [steps](PLAN.md#widget-desk). |
