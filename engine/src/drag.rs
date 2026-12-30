//! Critical Path Drag (DRAG-1): how much the project finish would shrink if
//! one activity's remaining duration were zero. The value is the working
//! time on the project calendar between the recalculated finish and the
//! original finish, so parallel paths cap it. Nested runs turn the option
//! off. Dates and float of the live model are left unchanged.
use crate::{
    model::{Model, TaskType},
    scheduler,
};

/// DRAG-1: fill `critical_path_drag` when the option is on. A leveled run
/// leaves every value unset. Nested schedule calls force the option off.
pub fn calculate_critical_path_drag(model: &mut Model) -> Result<(), String> {
    for a in &mut model.activities {
        a.critical_path_drag = None;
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
        if model.activities[i].rem <= 0 {
            model.activities[i].critical_path_drag = Some(0);
            continue;
        }
        let mut clone = model.clone();
        clone.options.compute_drag = false;
        // Path ranking is a report. It cannot change the trial finish.
        clone.options.multiple_float_paths = false;
        clone.activities[i].rem = 0;
        clone.rebuild_links()?;
        scheduler::schedule(&mut clone)?;
        let new_finish = clone.project.scd_end.unwrap_or(original_finish);
        let drag = shrink_minutes(model, new_finish, original_finish);
        model.activities[i].critical_path_drag = Some(drag);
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
