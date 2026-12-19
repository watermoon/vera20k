//! Optional campaign report. The outcome action owns both the reason and the location.

type Cell = (i16, i16);

pub fn report_target<'a>(
    key: &'a str,
    mode: &str,
    arrival: Cell,
    last_loss: Option<Cell>,
) -> Option<(&'a str, Option<Cell>)> {
    let label = key.strip_prefix("Report:")?.trim();
    if label.is_empty() || label.len() > 64 {
        return None;
    }
    let cell = match mode {
        "Cell" => (arrival != (0, 0)).then_some(arrival),
        "LastInfantry" => last_loss,
        "Waypoint" => None,
        _ => return None,
    };
    Some((label, cell))
}

#[cfg(all(test, tests_sim_trigger))]
mod tests {
    use super::*;

    #[test]
    fn normal_actions_and_unrecognized_options_leave_the_retail_route_alone() {
        for (key, mode) in [
            ("0", "0"),
            ("Report:", "Cell"),
            ("Report:X", "Other"),
            ("X", "Cell"),
        ] {
            assert!(report_target(key, mode, (11, 12), None).is_none());
        }
    }

    #[test]
    fn actual_arrival_and_last_loss_take_precedence_over_the_waypoint() {
        let cell = (11, 12);
        let loss = Some((23, 7));
        for (mode, expected) in [
            ("Cell", Some(cell)),
            ("LastInfantry", loss),
            ("Waypoint", None),
        ] {
            assert_eq!(
                report_target("Report:KW:KEY", mode, cell, loss),
                Some(("KW:KEY", expected))
            );
        }
        for mode in ["Cell", "LastInfantry"] {
            assert_eq!(
                report_target("Report:KW:KEY", mode, (0, 0), None),
                Some(("KW:KEY", None))
            );
        }
    }
}
