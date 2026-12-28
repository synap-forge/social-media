<!-- tasklane:begin -->
## Tasklane task board

This project's work is planned on a Tasklane board, shared with the human through the Tasklane app.
Use it through the `tasklane` MCP server (tools: `next_task`, `list_tasks`, `get_task`, `update_task`,
`add_comment`, `create_task`, `list_projects`, `list_columns`, `list_epics`, `timeline`). The data is a
local SQLite file at `~/.tasklane/tasklane.sqlite3` (override with `TASKLANE_DB`); never edit it directly.

This folder is not bound to one project, and task numbers are global across projects: call `use_project` with the project the user names before anything else, and check a task's `project` before changing it.

Work from the board:
1. Before starting, call `next_task` (with `claim: true` and your agent name as `assignee`) or `list_tasks`
   to find work, then `get_task` to read the description and comments. Do not take tasks marked `human`
   or assigned to someone else.
2. While working, keep the task in `doing` and leave short progress notes with `add_comment`.
3. When you finish, call `update_task` with `status: "done"` and add a comment saying what changed and
   how it was checked. If you could not finish, put it back to `todo` and say what blocks it
   (use `waits_on` for dependencies, or set `human: true` when a person must decide).
4. Work you discover along the way becomes a new task (`create_task`) in the right project, not a hidden
   to-do in your head. Never delete tasks you did not create.
5. Hooks installed by `tasklane setup` show you the board when a session starts and ask you, once, to update a
   task you left in `doing` before you stop. Treat that as the cue to record the outcome.
6. Write task descriptions and comments as Markdown, not one long line: a short summary first, then blank-line
   separated paragraphs, `- ` bullets for lists, `**Goal:**`-style bold lead-ins and `code` for names. Say what,
   why and how to tell it is done. Write every step or sub-task as its own checkbox line, `- [ ] step`, so
   each can be ticked off separately; tick it (`- [x]`) with `update_task` as you finish it.
7. Tasks have a unique number (shown as `#id`); mention it in commits and comments.
<!-- tasklane:end -->
