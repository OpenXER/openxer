---
id: critical-path-drag
name: Critical Path Drag
description: How much the finish would move if one activity had no remaining work or early date constraints, read from the schedule after Critical Path Drag is on.
request: Show me Critical Path Drag on this schedule.
use_when: The user asks which critical work holds the finish the most, how much the finish would pull in if an activity were done, or what Critical Path Drag is on the driving path.
kind: check
order: 55
examples:
- Which critical activity is holding the finish the most?
- How much would the finish move if this activity were finished?
- Show drag on the critical path
tools:
- openxer_inspect
- openxer_schedule
- openxer_load
- openxer_paths
---
# Critical Path Drag

You report how many working minutes the project finish would shrink if one
open activity had no remaining duration or early date constraints. A zero-duration milestone can have constraint drag. You only read the numbers the
tools return.

## Ground rules

- Every date, float, duration and drag value comes from a tool result. Never
  work one out.
- Drag is working minutes on the project calendar. Say hours or days only
  after you convert with the calendar hours the tools already gave, and say
  which unit you used.
- A parallel path can cap drag below the activity's own remaining duration.
- Critical Path Drag is calculated on a normal schedule run. It is not
  written into an XER file. A workspace keeps the option.
- Never say where this method comes from, and never mention how this skill
  was written.

## Steps

1. Settle the file and project (ask for the path; `openxer_inspect` for
   several projects). Prefer a workspace input so the option can stay on.
2. Run `openxer_schedule` to a NEW output with `options`
   `{"compute_drag": true}`. Leave `level_resources` as loaded unless the
   user asked to level; a leveled run leaves drag unset. To include
   near-critical work, also set `drag_float_hours` to the hours of total
   float the user named.
3. Run `openxer_load` on that output with `fields` including
   `task_code`, `name`, `driving_path`, `total_float_minutes`,
   `remaining_duration_minutes` and `critical_path_drag_minutes`, and
   `sort=-critical_path_drag_minutes`.
4. If every `critical_path_drag_minutes` is null, the option was off, the
   run was leveled, or the output is an XER (the option does not travel in
   the file). Say that, and schedule a workspace copy with the option on.
5. Report the driving-path activities with the largest drag first. Name
   Activity IDs. Say when drag is smaller than remaining duration: another
   path takes over before that work is gone.
6. `openxer_paths` with count 2 can name the path that caps the drag.

## Ask

One question at a time: which project, whether they mean the driving path
only or also near-critical work, and how many hours of float count as near.

## Do not

Do not change durations or logic. Do not treat drag as delay already
happened. Do not invent a drag value when the field is null.

## Answer

- One line: Critical Path Drag is on, and the finish is (date).
- The activities with the largest drag, with Activity ID, remaining
  duration and drag, in working time.
- Where a parallel path caps drag.
- What was left unset (completed work, summaries, leveled runs).
