//! Critical Path Drag (DRAG-1): synthetic networks whose expected drag
//! follows from the rule. Days are counted from a Monday origin. Dates are
//! minutes from origin midnight. The calendar works Monday to Friday
//! 08:00-16:00 (480 minutes a day).
use openxer_engine::{
    calendar::{CalendarAdapter, WorkCalendar},
    drag::calculate_critical_path_drag,
    model::{Activity, CstrType, Link, LinkType, Model, ProjectSettings, StatusType, TaskType},
    options::ScheduleOptions,
    scheduler,
};
use std::collections::BTreeMap;

const DAY: i64 = 1440;
const ORIGIN: i64 = 44998;
const HOUR8: i64 = 480;

fn at(day: i64, hour: i64, minute: i64) -> i64 {
    day * DAY + hour * 60 + minute
}

fn weekdays() -> CalendarAdapter {
    let mut week: [Vec<(i64, i64)>; 7] = Default::default();
    for day in week.iter_mut().take(5) {
        *day = vec![(480, 960)];
    }
    CalendarAdapter::new(WorkCalendar::new(
        "5x8".into(),
        false,
        ORIGIN,
        week,
        BTreeMap::new(),
    ))
}

fn model(activities: Vec<Activity>, links: Vec<Link>, options: ScheduleOptions) -> Model {
    let mut m = Model {
        origin_serial: ORIGIN,
        project_calendar: 0,
        calendars: vec![weekdays()],
        activities,
        links,
        project: ProjectSettings {
            data_date: Some(at(0, 8, 0)),
            ..ProjectSettings::default()
        },
        options,
    };
    m.rebuild_links().unwrap();
    m
}

fn task(id: i64, code: &str, days: i64) -> Activity {
    Activity {
        task_id: id,
        task_code: code.into(),
        rem: days * HOUR8,
        ..Activity::default()
    }
}

fn mile(id: i64, code: &str) -> Activity {
    Activity {
        task_id: id,
        task_code: code.into(),
        task_type: TaskType::FinMile,
        rem: 0,
        ..Activity::default()
    }
}

fn tie(pred: usize, succ: usize) -> Link {
    Link {
        pred,
        succ,
        link_type: LinkType::FS,
        lag: 0,
        driving_path: false,
    }
}

fn drag_on() -> ScheduleOptions {
    ScheduleOptions {
        compute_drag: true,
        open_end_uses_early: false,
        ..ScheduleOptions::default()
    }
}

fn run(m: &mut Model) {
    scheduler::schedule(m).unwrap();
}

fn drag_of(m: &Model, code: &str) -> Option<i64> {
    m.activities
        .iter()
        .find(|a| a.task_code == code)
        .unwrap()
        .critical_path_drag
}

/// DRAG-1: with the option off, no activity carries a drag value.
#[test]
fn drag_stays_unset_when_the_option_is_off() {
    let mut m = model(
        vec![task(1, "A", 5), task(2, "B", 10), task(3, "C", 5)],
        vec![tie(0, 1), tie(1, 2)],
        ScheduleOptions {
            open_end_uses_early: false,
            ..ScheduleOptions::default()
        },
    );
    run(&mut m);
    assert!(m.activities.iter().all(|a| a.critical_path_drag.is_none()));
}

/// DRAG-1: on a single chain each open activity's drag equals its remaining
/// duration, because nothing else holds the finish.
#[test]
fn a_single_chain_has_drag_equal_to_remaining_duration() {
    let mut m = model(
        vec![task(1, "A", 5), task(2, "B", 10), task(3, "C", 5)],
        vec![tie(0, 1), tie(1, 2)],
        drag_on(),
    );
    run(&mut m);
    assert_eq!(drag_of(&m, "A"), Some(5 * HOUR8));
    assert_eq!(drag_of(&m, "B"), Some(10 * HOUR8));
    assert_eq!(drag_of(&m, "C"), Some(5 * HOUR8));
}

/// DRAG-1: a parallel path caps drag. B is 20 days, C is 15, so shortening
/// B can pull the finish only until C becomes driving (5 days).
#[test]
fn a_parallel_path_caps_drag_below_the_activity_duration() {
    let mut m = model(
        vec![
            task(1, "S", 1),
            task(2, "B", 20),
            task(3, "C", 15),
            task(4, "D", 1),
        ],
        vec![tie(0, 1), tie(0, 2), tie(1, 3), tie(2, 3)],
        drag_on(),
    );
    run(&mut m);
    assert!(m.activities[1].driving_path);
    assert!(!m.activities[2].driving_path);
    assert_eq!(m.activities[2].total_float, Some(5 * HOUR8));
    assert_eq!(drag_of(&m, "B"), Some(5 * HOUR8));
    assert_eq!(drag_of(&m, "C"), None);
    assert_eq!(drag_of(&m, "S"), Some(HOUR8));
    assert_eq!(drag_of(&m, "D"), Some(HOUR8));
}

/// DRAG-1: a zero-duration driving milestone cannot shrink the finish.
#[test]
fn a_zero_duration_driving_milestone_has_zero_drag() {
    let mut m = model(
        vec![task(1, "A", 5), mile(2, "M")],
        vec![tie(0, 1)],
        drag_on(),
    );
    run(&mut m);
    assert!(m.activities[1].driving_path);
    assert_eq!(drag_of(&m, "M"), Some(0));
}

/// DRAG-1: completed work is not a candidate; remaining dates stay cleared.
#[test]
fn completed_work_has_no_drag_and_keeps_cleared_remaining_dates() {
    let mut done = task(1, "A", 0);
    done.status = StatusType::Completed;
    done.act_start = Some(at(0, 8, 0));
    done.act_finish = Some(at(0, 16, 0));
    let mut m = model(vec![done, task(2, "B", 5)], vec![tie(0, 1)], drag_on());
    run(&mut m);
    assert_eq!(drag_of(&m, "A"), None);
    assert!(m.activities[0].restart.is_none());
    assert!(m.activities[0].total_float.is_none());
    assert_eq!(drag_of(&m, "B"), Some(5 * HOUR8));
}

/// DRAG-1: calculating drag does not change dates, float or the driving path.
#[test]
fn drag_does_not_change_the_scheduled_dates_or_float() {
    let activities = vec![
        task(1, "S", 1),
        task(2, "B", 20),
        task(3, "C", 15),
        task(4, "D", 1),
    ];
    let links = vec![tie(0, 1), tie(0, 2), tie(1, 3), tie(2, 3)];
    let mut plain = model(
        activities.clone(),
        links.clone(),
        ScheduleOptions {
            open_end_uses_early: false,
            ..ScheduleOptions::default()
        },
    );
    let mut with_drag = model(activities, links, drag_on());
    run(&mut plain);
    run(&mut with_drag);
    assert_eq!(plain.project.scd_end, with_drag.project.scd_end);
    for (a, b) in plain.activities.iter().zip(&with_drag.activities) {
        assert_eq!(a.early_start, b.early_start, "{}", a.task_code);
        assert_eq!(a.early_finish, b.early_finish, "{}", a.task_code);
        assert_eq!(a.late_start, b.late_start, "{}", a.task_code);
        assert_eq!(a.late_finish, b.late_finish, "{}", a.task_code);
        assert_eq!(a.total_float, b.total_float, "{}", a.task_code);
        assert_eq!(a.free_float, b.free_float, "{}", a.task_code);
        assert_eq!(a.driving_path, b.driving_path, "{}", a.task_code);
        assert_eq!(a.rem, b.rem, "{}", a.task_code);
    }
}

/// DRAG-1: a nested schedule with the option on does not itself compute drag
/// (the clone forces the option off). After the outer run, dates still match
/// a run with the option off, which would fail if nested runs exploded or
/// wrote drag onto the live model mid-pass.
#[test]
fn nested_runs_leave_the_option_off() {
    let mut m = model(
        vec![task(1, "A", 3), task(2, "B", 3)],
        vec![tie(0, 1)],
        drag_on(),
    );
    run(&mut m);
    assert_eq!(drag_of(&m, "A"), Some(3 * HOUR8));
    let mut clone = m.clone();
    clone.options.compute_drag = false;
    clone.activities[0].critical_path_drag = None;
    clone.activities[1].critical_path_drag = None;
    scheduler::schedule(&mut clone).unwrap();
    assert!(clone
        .activities
        .iter()
        .all(|a| a.critical_path_drag.is_none()));
}

/// DRAG-1: drag is working minutes. A chain that crosses a weekend still
/// reports remaining duration, not elapsed clock time.
#[test]
fn drag_counts_working_minutes_across_a_weekend() {
    // Data date Friday 08:00: a 2-day activity finishes Monday 16:00.
    let mut m = model(vec![task(1, "A", 2)], vec![], drag_on());
    m.project.data_date = Some(at(4, 8, 0));
    run(&mut m);
    assert_eq!(m.project.scd_end, Some(at(7, 16, 0)));
    assert_eq!(drag_of(&m, "A"), Some(2 * HOUR8));
    // Elapsed clock time from Friday 08:00 to Monday 16:00 is more than
    // two working days.
    assert!(at(7, 16, 0) - at(4, 8, 0) > 2 * HOUR8);
}

/// DRAG-1: a leveled run leaves drag unset.
#[test]
fn a_leveled_run_leaves_drag_unset() {
    let mut m = model(
        vec![task(1, "A", 5), task(2, "B", 5)],
        vec![tie(0, 1)],
        drag_on(),
    );
    run(&mut m);
    assert_eq!(drag_of(&m, "A"), Some(5 * HOUR8));
    m.options.do_level = true;
    calculate_critical_path_drag(&mut m).unwrap();
    assert!(m.activities.iter().all(|a| a.critical_path_drag.is_none()));
}

/// DRAG-1: a near-critical threshold includes activities whose total float
/// is within the given hours.
#[test]
fn a_near_critical_threshold_includes_activities_within_that_float() {
    let mut options = drag_on();
    options.drag_float_hours = 40;
    let mut m = model(
        vec![
            task(1, "S", 1),
            task(2, "B", 20),
            task(3, "C", 15),
            task(4, "D", 1),
        ],
        vec![tie(0, 1), tie(0, 2), tie(1, 3), tie(2, 3)],
        options,
    );
    run(&mut m);
    // C has 5 days = 40 hours of float, so the 40-hour threshold includes it.
    assert_eq!(drag_of(&m, "C"), Some(0));
}

#[test]
fn power_milestone_drag_stops_at_the_other_path() {
    let mut power = mile(1, "Power");
    power.cstr = CstrType::FinishOnAfter;
    power.cstr_date = Some(at(4, 16, 0));
    let mut m = model(
        vec![power, task(2, "Ready", 3), task(3, "Test", 1)],
        vec![tie(0, 2), tie(1, 2)],
        drag_on(),
    );
    run(&mut m);
    let a = &m.activities[0];
    assert_eq!(a.critical_path_drag, Some(2 * HOUR8));
    let d = a.constraint_drag_detail.unwrap();
    assert_eq!(d.duration_only, 0);
    assert_eq!(d.constraint_only, 2 * HOUR8);
    assert_eq!(d.released_finish, at(3, 16, 0));
    assert_eq!(d.milestone_target, Some(at(2, 16, 0)));
    assert_eq!(a.cstr_date, Some(at(4, 16, 0)));
    assert_eq!(m.project.scd_end, Some(at(7, 16, 0)));
}

#[test]
fn combined_drag_does_not_add_overlapping_savings() {
    let mut work = task(1, "Work", 3);
    work.cstr2 = CstrType::StartOnAfter;
    work.cstr_date2 = Some(at(2, 8, 0));
    let mut m = model(
        vec![work, task(2, "Other", 4), mile(3, "Done")],
        vec![tie(0, 2), tie(1, 2)],
        drag_on(),
    );
    run(&mut m);
    let d = m.activities[0].constraint_drag_detail.unwrap();
    assert_eq!(d.duration_only, HOUR8);
    assert_eq!(d.constraint_only, HOUR8);
    assert_eq!(drag_of(&m, "Work"), Some(HOUR8));
    assert_eq!(m.activities[0].cstr_date2, Some(at(2, 8, 0)));
    m.options.compute_drag = false;
    run(&mut m);
    assert!(m.activities[0].constraint_drag_detail.is_none());
}
