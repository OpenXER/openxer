//! Critical Path Drag (DRAG-1): how much the project finish would shrink if
//! one activity's remaining duration and early date gates were removed. The value is the working
//! time on the project calendar between the recalculated finish and the
//! original finish, so parallel paths cap it. Nested runs turn the option
//! off. Dates and float of the live model are left unchanged.
use crate::{
    model::{Activity, ConstraintDragDetail, CstrType, Model, TaskType},
    scheduler,
};

/// DRAG-1: fill `critical_path_drag` when the option is on. A leveled run
/// leaves every value unset. Nested schedule calls force the option off.
pub fn calculate_critical_path_drag(model: &mut Model) -> Result<(), String> {
    for a in &mut model.activities {
        a.critical_path_drag = None;
        a.constraint_drag_detail = None;
    }
    if !model.options.compute_drag || model.options.do_level {
        return Ok(());
    }
    let Some(original_finish) = model.project.scd_end else {
        return Ok(());
    };
    let threshold = model.options.drag_float_hours.saturating_mul(60);
    let candidates: Vec<usize> = model
        .activities
        .iter()
        .enumerate()
        .filter_map(|(i, a)| {
            if a.is_completed() || matches!(a.task_type, TaskType::Loe | TaskType::Wbs) {
                return None;
            }
            let near =
                model.options.drag_float_hours > 0 && a.total_float.is_some_and(|f| f <= threshold);
            (a.driving_path || near).then_some(i)
        })
        .collect();
    for i in candidates {
        let a = &model.activities[i];
        let duration = a.rem > 0;
        let primary = a.cstr.early_gate() && a.cstr_date.is_some();
        let secondary = a.cstr2.early_gate() && a.cstr_date2.is_some();
        let trial = |change: &dyn Fn(&mut Activity)| -> Result<_, String> {
            let mut copy = model.clone();
            copy.options.compute_drag = false;
            copy.options.multiple_float_paths = false;
            change(&mut copy.activities[i]);
            copy.rebuild_links()?;
            scheduler::schedule(&mut copy)?;
            let finish = copy.project.scd_end.unwrap_or(original_finish);
            let activity = &copy.activities[i];
            Ok((
                shrink_minutes(model, finish, original_finish),
                finish,
                activity.late_finish,
            ))
        };
        let duration_only = if duration {
            trial(&|t| t.rem = 0)?.0
        } else {
            0
        };
        let (value, detail) = if primary || secondary {
            let release = |t: &mut Activity| {
                if primary {
                    t.cstr = CstrType::None;
                    t.cstr_date = None;
                }
                if secondary {
                    t.cstr2 = CstrType::None;
                    t.cstr_date2 = None;
                }
            };
            let (constraint_only, released_finish, late) = trial(&release)?;
            let combined = if duration {
                trial(&|t| {
                    release(t);
                    t.rem = 0;
                })?
                .0
            } else {
                constraint_only
            };
            // A late date can reflect another deadline. Test it before
            // showing it as a target for the same project finish.
            let mut milestone_target = None;
            if constraint_only > 0 && a.task_type == TaskType::FinMile && primary != secondary {
                let (kind, date) = if primary {
                    (a.cstr, a.cstr_date)
                } else {
                    (a.cstr2, a.cstr_date2)
                };
                if let Some(target) = late.filter(|d| Some(*d) < date && kind.ef_replaces()) {
                    let (_, finish, _) = trial(&|t| {
                        if primary {
                            t.cstr_date = Some(target);
                        } else {
                            t.cstr_date2 = Some(target);
                        }
                    })?;
                    if finish == released_finish {
                        milestone_target = Some(target);
                    }
                }
            }
            (
                combined,
                Some(ConstraintDragDetail {
                    duration_only,
                    constraint_only,
                    released_finish,
                    milestone_target,
                }),
            )
        } else {
            (duration_only, None)
        };
        model.activities[i].critical_path_drag = Some(value);
        model.activities[i].constraint_drag_detail = detail;
    }
    Ok(())
}

/// Working minutes the finish moved earlier, on the project calendar.
fn shrink_minutes(model: &Model, new_finish: i64, original_finish: i64) -> i64 {
    if new_finish >= original_finish {
        return 0;
    }
    model
        .calendars
        .get(model.project_calendar)
        .map(|cal| cal.between(new_finish, original_finish).max(0))
        .unwrap_or(original_finish - new_finish)
}

/// Fill drag from stored dates, float and driving flags when the option is
/// on. Used after a workspace load: drag is not an XER field.
pub fn fill_critical_path_drag(model: &mut Model) -> Result<(), String> {
    if model.options.compute_drag {
        calculate_critical_path_drag(model)?;
    }
    Ok(())
}
