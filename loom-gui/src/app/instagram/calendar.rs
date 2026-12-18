//! Times are displayed and edited as local wall time. Each release gets an
//! explicit UTC offset for export, so DST does not shift the weekly rhythm.
use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveTime, TimeZone};
use loom_core::instagram::Plan;

pub const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

pub fn tomorrow() -> String {
    Local::now().date_naive().succ_opt().unwrap().to_string()
}

pub fn slots(plan: &Plan) -> Result<Vec<DateTime<Local>>, String> {
    if plan.times.iter().all(String::is_empty) {
        return Err("Pick at least one posting day in Timing.".into());
    }
    let mut day = NaiveDate::parse_from_str(&plan.start, "%Y-%m-%d")
        .map_err(|_| "Enter a start date as YYYY-MM-DD.")?;
    let mut times = [None; 7];
    for (i, s) in plan.times.iter().enumerate() {
        if !s.is_empty() {
            times[i] =
                Some(NaiveTime::parse_from_str(s, "%H:%M").map_err(|_| {
                    format!("Enter the {} time as HH:MM, using 24 hours.", DAYS[i])
                })?);
        }
    }
    let mut out = Vec::with_capacity(plan.queue().len());
    while out.len() < plan.queue().len() {
        if let Some(time) = times[day.weekday().num_days_from_monday() as usize] {
            let local = day.and_time(time);
            let stamp = Local
                .from_local_datetime(&local)
                .single()
                .filter(|d| d.naive_local() == local)
                .ok_or_else(|| {
                    format!(
                        "{local} is skipped or repeated by a clock change. Choose another time."
                    )
                })?;
            out.push(stamp);
        }
        day = day.succ_opt().ok_or("Check your start date.")?;
    }
    Ok(out)
}

pub fn short(stamp: &DateTime<Local>) -> String {
    stamp.format("%a %b %-d  ·  %-I:%M %p").to_string()
}

pub fn ready(plan: &Plan) -> Result<Vec<DateTime<Local>>, String> {
    if plan.queue().is_empty() {
        return Err("Add at least one planned post.".into());
    }
    let slots = slots(plan)?;
    if slots[0] <= Local::now() {
        return Err(
            "The first slot is past. Set a later start date or mark posted items as current."
                .into(),
        );
    }
    if slots
        .last()
        .is_some_and(|s| s.timestamp() >= loom_core::instagram::SCHEDULE_CUTOFF)
    {
        return Err("TryPost requires a release date before 19 January 2038.".into());
    }
    Ok(slots)
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_core::instagram::Section;
    #[test]
    fn schedule_uses_local_days_and_wall_clock() {
        let mut p = Plan::default();
        p.assign(
            &["a".into(), "b".into(), "c".into(), "d".into()],
            Section::Queue,
        );
        p.start = "2027-03-12".into();
        p.times[1] = "12:15".into();
        p.times[4] = "18:00".into();
        let days = slots(&p)
            .unwrap()
            .iter()
            .map(|t| t.format("%m-%d %H:%M").to_string())
            .collect::<Vec<_>>();
        assert_eq!(
            days,
            ["03-12 18:00", "03-16 12:15", "03-19 18:00", "03-23 12:15"]
        );
    }
    #[test]
    fn bad_or_unset_schedules_do_not_go_out() {
        let mut p = Plan::default();
        assert!(slots(&p).is_err());
        p.times[6] = "27:30".into();
        p.start = "2028-01-01".into();
        assert!(slots(&p).is_err());
        p.times[6] = "20:00".into();
        p.start = "2027-02-29".into();
        assert!(slots(&p).is_err());
        p.start = "2000-12-22".into();
        p.assign(&["x".into()], Section::Queue);
        assert!(ready(&p).is_err());
    }
}
