//! Timed defence: move only the scripted countdown and one-shot event 13 deadlines.
//! Units, orders, cooldowns and the simulation frame are never fast-forwarded.
use super::{LOGICAL_FRAMES_PER_SECOND, TriggerRuntime};
use crate::sim::scenario_session::ScenarioTimerAction;
use crate::sim::world::Simulation;

const WARNING: &str = "01000003";
const FIRST_WAVE: &str = "01000014";

impl TriggerRuntime {
    /// Opt in through the scenario's opening actions and their actual owner.
    /// A coincidentally numbered timer on an ordinary map is not sufficient.
    pub fn deployment_owner(&self, player: &str) -> bool {
        self.tables().trigger_types.iter().any(|opening| {
            opening.id == "01000001"
                && opening.owner.as_deref() == Some(player)
                && opening.actions.iter().any(|a| a.entry.kind == 27)
                && opening.actions.iter().any(|a| {
                    a.entry.kind == 11 && a.entry.csf_label() == "KW:START"
                })
        })
    }

    /// Read deadlines from the authored map, even after the warning fires.
    pub fn deployment_times(&self) -> Option<(u32, u32)> {
        let seconds = |id: &str| {
            let definition = self.trigger_definition_view(id)?;
            let [event] = definition.events.as_slice() else {
                return None;
            };
            (event.kind == 13 && event.value > 0).then_some(event.value as u32)
        };
        let warning = seconds(WARNING)?;
        let attack = seconds(FIRST_WAVE)?;
        (warning < attack).then_some((warning, attack))
    }
}

impl Simulation {
    /// A command's requested stage is authoritative for replay. If natural
    /// play reached it before ingress, consume the stale click without action.
    pub(crate) fn advance_deployment(&mut self, after_warning: bool) -> bool {
        let rt = &mut self.trigger_runtime;
        let Some((left, _)) = self.session.scenario_timer_view() else {
            return false;
        };
        let Some((warning, attack)) = rt.deployment_times() else {
            return false;
        };
        let Some(duration) = rt
            .trigger_definition_view("01000001")
            .and_then(|d| d.actions.into_iter().find(|a| a.kind == 27))
            .and_then(|a| a.value)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n > attack && n <= (i32::MAX / LOGICAL_FRAMES_PER_SECOND) as u32)
        else {
            return false;
        };
        let frames_left = |at: u32| (duration - at) as i32 * LOGICAL_FRAMES_PER_SECOND;
        if left <= frames_left(attack) || after_warning != (left <= frames_left(warning)) {
            return false;
        }
        let target = if after_warning { FIRST_WAVE } else { WARNING };
        let now = self.session.binary_frame() as i32;
        let Some(delta) = rt
            .triggers
            .iter()
            .flatten()
            .find(|t| {
                t.enabled && !t.pending && rt.tables().trigger_types[t.type_index].id == target
            })
            .map(|t| t.timer.remaining(now))
            .filter(|&n| n > 0)
        else {
            return false;
        };

        // Leave non-timed loss conditions and the cell-based rescue untouched.
        // Elapsed orders and deployment tips must not burst out on the same poll.
        for index in 0..rt.triggers.len() {
            let Some(trigger) = rt.trigger(index) else {
                continue;
            };
            let typ = &rt.tables().trigger_types[trigger.type_index];
            if !trigger.enabled
                || trigger.pending
                || typ.events.len() != 1
                || typ.events[0].condition.kind != 13
            {
                continue;
            }
            let remaining = trigger.timer.remaining(now);
            let live = rt.triggers[index].as_mut().unwrap();
            if remaining < delta {
                live.enabled = false;
            } else {
                live.timer.start(now, remaining - delta);
            }
        }
        let at = if after_warning { attack } else { warning };
        self.session
            .change_scenario_timer(ScenarioTimerAction::Set((duration - at) as i32));
        true
    }
}

#[cfg(all(test, tests_sim_trigger))]
mod tests {
    use super::*;
    use crate::sim::trigger_runtime::tests::{event_ingress_fixture, install_event_ingress_map};

    fn fixture() -> Simulation {
        let (mut sim, rules, _, _) = event_ingress_fixture();
        let mut map = String::from(
            "[Actions]\n01000001=1,27,0,900,0,0,0,0,A\n[Triggers]\n01000001=Country0,<none>,Clock,0,1,1,1,0\n",
        );
        let events = [
            ("01000002", 12),
            ("01000003", 132),
            ("01000014", 150),
            ("01000015", 192),
            ("01000005", 528),
            ("01000007", 702),
            ("0100001E", 822),
        ];
        for (id, _) in events {
            map.push_str(&format!("{id}=Country0,<none>,Timed,0,1,1,1,0\n"));
        }
        map.push_str("[Events]\n");
        for (id, seconds) in events {
            map.push_str(&format!("{id}=1,13,0,{seconds}\n"));
        }
        map.push_str("[Tags]\n");
        for (id, _) in events {
            map.push_str(&format!("T{id}=0,Timed,{id}\n"));
        }
        install_event_ingress_map(&mut sim, &rules, &map);
        for (id, _) in events {
            let typ = sim
                .trigger_runtime
                .tag_type_for_test(&format!("T{id}"))
                .unwrap();
            sim.shared_trigger_tag_for_test(typ);
        }
        sim.session
            .change_scenario_timer(ScenarioTimerAction::Set(900));
        sim
    }

    fn remaining(sim: &Simulation, id: &str) -> Option<i32> {
        sim.trigger_runtime
            .armed_trigger_views(sim.session.binary_frame() as i32)
            .into_iter()
            .find(|view| view.trigger_id == id && view.enabled)
            .and_then(|view| view.timer_remaining_frames)
    }

    #[test]
    fn deployment_requires_a_matching_timed_defence_and_player() {
        let (mut sim, rules, _, _) = event_ingress_fixture();
        let map = "[Triggers]\n01000001=Country0,<none>,Start,0,1,1,1,0\n[Actions]\n01000001=2,27,0,901,0,0,0,0,A,11,4,KW:START,0,0,0,0,A\n";
        install_event_ingress_map(&mut sim, &rules, map);
        assert!(sim.trigger_runtime.deployment_owner("Country0"));
        assert!(!sim.trigger_runtime.deployment_owner("Country1"));
        assert!(!fixture().trigger_runtime.deployment_owner("Country0"));
    }

    #[test]
    fn early_ready_keeps_every_deadline_and_does_not_move_simulation_time() {
        let mut sim = fixture();
        sim.session.set_binary_frame_for_test(17);
        assert!(!sim.advance_deployment(true));
        assert!(sim.advance_deployment(false));
        assert_eq!(sim.session.binary_frame(), 17);
        assert_eq!(sim.session.campaign_countdown_frames(), 768 * 15);
        assert_eq!(remaining(&sim, "01000002"), None);
        assert_eq!(remaining(&sim, "01000003"), Some(0));
        assert_eq!(remaining(&sim, "01000014"), Some(18 * 15));
        assert_eq!(remaining(&sim, "01000015"), Some(60 * 15));
        assert_eq!(remaining(&sim, "01000005"), Some(396 * 15));
        assert_eq!(remaining(&sim, "01000007"), Some(570 * 15));
        assert_eq!(remaining(&sim, "0100001E"), Some(690 * 15));
        assert!(!sim.advance_deployment(false));
        sim.session.set_binary_frame_for_test(37);
        assert!(sim.advance_deployment(true));
        assert_eq!(sim.session.campaign_countdown_frames(), 750 * 15);
        assert_eq!(remaining(&sim, "01000014"), Some(0));
        assert_eq!(remaining(&sim, "01000015"), Some(42 * 15));
        assert!(!sim.advance_deployment(true));
    }

    #[test]
    fn no_rewind_at_warning_or_first_wave_or_while_stopped() {
        for frame in [132 * 15, 150 * 15 - 1, 150 * 15, 150 * 15 + 1] {
            let mut sim = fixture();
            sim.session.set_binary_frame_for_test(frame);
            assert!(!sim.advance_deployment(false));
            assert_eq!(sim.advance_deployment(true), frame < 150 * 15);
            assert_eq!(sim.session.binary_frame(), frame);
        }
        let mut sim = fixture();
        sim.session.change_scenario_timer(ScenarioTimerAction::Stop);
        assert!(!sim.advance_deployment(false));
    }
}
